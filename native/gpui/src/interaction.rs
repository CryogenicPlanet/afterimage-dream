//! Both local commands and model tool calls pass through the same world rules.
//! Build geometry first. No JS is given handles to native physics or the UI.
use crate::{
    construction::Stage,
    data::*,
    dynamics::Stand,
    game::{Follow, Game, spread},
    hotel::Hotel,
    mind::{RevealStage, Trigger},
    navigation::{BODY_HEIGHT, Routes, STEP_DOWN, Solid},
    persona::Aim,
    stage::Camera,
    vigilance::Impact,
};
use anyhow::{Result, bail, ensure};
use dream_layers::{Departure, Depth, Perception};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};

/// A glance precedes a walk. A fire or an active performance may delay
/// the walk, and a new direction from the player cancels it.
pub(crate) struct CheckSecret {
    after: f32,
    until: f32,
    direction: u32,
    goal: Option<Vec3>,
}

impl Game {
    pub(crate) fn inception(&self) -> Option<&'static InceptionMission> {
        if self.sandbox || self.frame.is_some() {
            return None;
        }
        self.dream.mission().inception.as_ref()
    }

    fn anchored(&self) -> bool {
        self.discovered("anchor")
            || self
                .dream
                .mission()
                .clues
                .keys()
                .any(|key| self.discovered(key))
    }

    pub(crate) fn conviction_hint(&self, i: usize) -> String {
        let mind = &self.mind.cast[i];
        let Some(seed) = &mind.seed else {
            return String::new();
        };
        let hint = if mind.is_adopted() {
            "It feels like his own decision. R back to the hotel, then speak to Julian."
        } else if !mind.has_trigger(Trigger::Promise) {
            "Ask Julian about his promise to Mira."
        } else {
            "Tab · Make it snow in Julian’s dream."
        };
        format!("Conviction {}%   ·   {hint}", seed.conviction)
    }

    fn plant_at_vault(&mut self, idea: &InceptionMission) -> String {
        let i = idea.host();
        if !self.anchored() {
            return "Find the anchor first. At the hotel, read the toast or ask Julian about his father.".into();
        }
        if self.set.memory.is_none_or(|w| w.owner != i) {
            return "Enter Julian’s dream with F. Try going through Leon for a deeper imprint."
                .into();
        }
        if !self.safe_opened {
            return "Find the torn plan near the entrance. Reach Julian’s vault and crack the safe first.".into();
        }
        if !self.alive(i) || self.people[i].frozen() {
            return "The dreamer can’t feel the thought right now.".into();
        }
        let now = self.time();
        let depth = self.dives.depth() as u8;
        self.mind.cast[i].plant_in_vault(&idea.thesis, depth, now);
        self.evidence("idea", format!("Julian’s vault   /   {}", idea.thesis));
        format!(
            "The seed takes root inside the rings. “{}”\n{}",
            idea.thesis,
            self.conviction_hint(i)
        )
    }

    fn tick_inception(&mut self, idea: &InceptionMission) {
        let i = idea.host();
        if let Some(world) = self.set.memory {
            // E records a real keepsake in this room. Never use the shared
            // evidence ledger here, since another host can share the depth.
            if world.owner == i
                && self.safe_opened
                && self.remembered()
                && self.mind.cast[i]
                    .seed
                    .as_ref()
                    .is_none_or(|s| s.layer_depth < self.dives.depth() as u8)
                && self.alive(i)
                && !self.people[i].frozen()
            {
                if !self.anchored() && self.opened.contains("missing_anchor") {
                    return;
                }
                if !self.anchored() {
                    self.opened.insert("missing_anchor".into());
                }
                let line = self.plant_at_vault(idea);
                self.say(line, 9.);
            }
        } else {
            // Blood must accept only the groom's decision. The seeded courier
            // remains the subject of clues, never a winning accusation.
            if self.step_no == 1 {
                self.r.partner = i as i32;
            }
            if self.dialogue.decision && self.mind.cast[i].is_adopted() {
                self.blood(100 + i as i32);
            } else if !self.opened.contains("anchor") && self.anchored() {
                self.record_anchor(idea);
            } else if self.step_no.is_multiple_of(2) {
                // Keep the hotel's warning bell but give the planting objective.
                let left = self.r.deadline - self.r.ticks;
                if left == 45 * 30 || left == 20 * 30 {
                    let action = if self.mind.cast[i].is_adopted() {
                        "Speak to Julian before he signs."
                    } else {
                        "Reinforce the thought in Julian’s dream."
                    };
                    self.say(format!("{} seconds to midnight. {action}", left / 30), 6.);
                }
            }
        }
    }

    pub(crate) fn record_anchor(&mut self, idea: &InceptionMission) {
        if !self.opened.contains("anchor") {
            let line = format!(
                "First snow   /   {}\nF into Julian’s dream. Open his vault and take the rings, or ask the Architect to plant the seed.",
                idea.anchor
            );
            self.evidence("anchor", line.clone());
            self.say(line, 9.);
        }
    }

    fn secret_spot(&self) -> Option<Vec2> {
        if self.set.memory.is_some() {
            return self.vault_approach().or_else(|| self.safe_position());
        }
        if self.dream.index == 1 {
            return self.safe_position();
        }
        // With the partition intact the subject checks its ballroom face.
        // Once opened, go all the way to the luggage.
        if self.mood.cuts.is_empty() {
            Some(vec2(0., 8.1))
        } else {
            self.sites()
                .find(|t| t.room == "garage")
                .map(|t| t.point.xz())
        }
    }

    pub(crate) fn begin_secret_check(&mut self) {
        let Some(i) = self.subject() else { return };
        let Some(at) = self.secret_spot() else { return };
        let now = self.time();
        let a = &mut self.people[i];
        a.notice.glance = Some(at);
        a.notice.glance_until = now + 2.;
        self.dialogue.check = Some(CheckSecret {
            after: now + 0.75,
            until: now + 48.,
            direction: a.direction,
            goal: None,
        });
    }

    pub(crate) fn tick_secret_check(&mut self) {
        if let Some(idea) = self.inception() {
            self.tick_inception(idea);
        }
        // A gather command moves real people. Count the isolation only
        // once the last listener actually walks out of earshot.
        if self.dialogue.clearing_until > self.time()
            && let Some(i) = self.subject()
            && !self.overheard(i)
        {
            self.dialogue.clearing_until = 0.;
            self.shock_subject(false);
        }
        let Some(mut check) = self.dialogue.check.take() else {
            return;
        };
        let Some(i) = self.subject() else { return };
        let now = self.time();
        let a = &self.people[i];
        if now > check.until
            || !self.alive(i)
            || a.direction != check.direction
            || self.mind.cast[i].stage == RevealStage::Cracked
            || self.hunted()
        {
            return;
        }
        // During a crowd warning the dreamer waits for the witnesses to
        // look away before risking the walk.
        let watched = self.r.tension >= crate::vigilance::WATCH
            && a.notice.unusual.is_some_and(|t| now - t < 7.);
        if self.mood.fire
            || self.director.current.is_some()
            || watched
            || a.frozen()
            || a.burning()
            || a.reaction.is_some_and(|r| r.fleeing)
        {
            check.goal = None;
        } else if let Some(goal) = check.goal {
            if xz(a.pos, a.floor).distance_squared(goal) < 1.21 {
                if let Some(at) = self.secret_spot() {
                    self.people[i].notice.glance = Some(at);
                    self.people[i].notice.glance_until = now + 1.;
                }
                if self.focus() == Some(i) && self.sight_of_player(i) {
                    let before = self.mind.cast[i].stage;
                    self.mind.cast[i].catch_tell();
                    if self.set.memory.is_some() {
                        self.reveal_vault(&format!(
                            "{}’s tell gave away the hidden vault.",
                            NAMES[i]
                        ));
                    }
                    self.evidence(
                        "tell",
                        format!(
                            "{}  /  I caught them checking the {}.",
                            NAMES[i],
                            self.area_label(goal.xz())
                        ),
                    );
                    self.resolve_pressure(i, before);
                    return;
                }
            } else if a.route.is_empty() {
                check.goal = None;
            }
        } else if now >= check.after && !self.at_chat(i) && a.errand.is_none() {
            check.after = now + 1.;
            if let Some(at) = self
                .vault_approach_3d()
                .or_else(|| self.secret_spot().map(|p| xz(p, 0.)))
                && let Some(goal) = self.landing_3d_where(i, at, 2.2, |_| true)
                && self.go_3d(i, goal, "Glancing over a shoulder", 18.)
            {
                self.people[i].directed = now + 12.;
                check.goal = Some(goal);
            }
        }
        self.dialogue.check = Some(check);
    }

    fn shock_subject(&mut self, blatant: bool) {
        let Some(i) = self.subject() else { return };
        if !self.alive(i) || self.people[i].frozen() {
            return;
        }
        let scene = self.scene_id();
        let extraction = self.inception().is_none();
        let defense = &mut self.mind.cast[i];
        let before = defense.stage;
        defense.shock(blatant);
        if blatant {
            self.assess(i, 3);
        } else if extraction {
            defense.reinforce_seed(30, Trigger::Shock(scene));
        }
        self.resolve_pressure(i, before);
        if self.mind.cast[i].stage == RevealStage::Rattled
            && self.dialogue.check.is_none()
            && !self.opened.contains("tell")
        {
            self.begin_secret_check();
        }
    }

    pub(crate) fn seed_request(&mut self, who: crate::game::Channel, text: &str) -> Option<String> {
        use crate::game::Channel;
        if let Some(idea) = self.inception() {
            let (command, thesis) = text.split_once(':').unwrap_or((text, ""));
            match command
                .trim()
                .trim_end_matches(['!', '.', '?'])
                .to_ascii_lowercase()
                .as_str()
            {
                "plant seed" | "plant the seed" | "plant idea" | "plant the idea" => {}
                _ => return None,
            }
            if who != Channel::Architect {
                return Some("Use Tab to ask the Architect to plant the seed.".into());
            }
            let thesis = thesis.trim().to_lowercase();
            if !thesis.is_empty()
                && !(thesis.contains("merger")
                    && [
                        "call off",
                        "cancel",
                        "stop",
                        "reject",
                        "abandon",
                        "walk away",
                        "refuse",
                    ]
                    .iter()
                    .any(|verb| thesis.contains(verb)))
            {
                return Some(format!(
                    "Your assignment is “{}” Try “plant the seed”.",
                    idea.thesis
                ));
            }
            let line = self.plant_at_vault(idea);
            self.say(&line, 9.);
            self.notice(Stage::Reply, &line);
            return Some(line);
        }
        let (command, thesis) = text.split_once(':')?;
        if !command.trim().eq_ignore_ascii_case("plant seed") {
            return None;
        }
        let Some(world) = self.set.memory.filter(|_| !self.sandbox) else {
            return Some("Enter a personal dream to plant an idea.".into());
        };
        let i = world.owner;
        if !self.alive(i)
            || self.people[i].frozen()
            || matches!(who, Channel::Guest(j) if j != i || !self.can_talk(i))
        {
            return Some("That’s a thought for the dreamer.".into());
        }
        let thesis = thesis.trim().trim_end_matches(['.', '!', '?']).trim();
        if thesis.is_empty()
            || thesis.chars().count() > 120
            || thesis.chars().any(char::is_control)
            || self.blocks_disclosure(i, thesis)
        {
            return Some("Try one short thought without a suspect’s name.".into());
        }
        let now = self.time();
        self.mind.cast[i].plant_seed(thesis.to_owned(), self.dives.depth() as u8, now);
        Some(match who {
            Channel::Architect => format!(
                "{} is turning the thought over. Echo it in conversation or stir the room.",
                NAMES[i]
            ),
            Channel::Guest(_) => "That thought… I’ve had it before, haven’t I?".into(),
        })
    }
}

mod sites;
pub(crate) use sites::{Plot, Support, carry_supported};

// Counts must be whole. In particular, never round a fractional lap or passage.
pub(crate) fn count(s: &str) -> Option<u32> {
    if s.bytes().all(|c| c.is_ascii_digit()) {
        return s.parse().ok();
    }
    const SMALL: &str = "zero one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen nineteen";
    const TENS: &str = "twenty thirty forty fifty sixty seventy eighty ninety";
    let index = |list: &str, word: &str| {
        list.split_whitespace()
            .position(|w| w == word)
            .map(|i| i as u32)
    };
    if let Some(n) = index(SMALL, s) {
        return Some(n);
    }
    let (t, u) = match s.split_once(['-', ' ']) {
        Some((t, u)) => (t, index(SMALL, u).filter(|n| (1..=9).contains(n))?),
        None => (s, 0),
    };
    Some(10 * (2 + index(TENS, t)?) + u)
}

fn percent(s: &str) -> Option<f64> {
    let n = s
        .strip_suffix('%')
        .or_else(|| s.strip_suffix("percent"))?
        .trim();
    Some(n.parse::<f64>().ok().or_else(|| count(n).map(f64::from))? / 100.)
}

// Only absolute rates. Leave relative, conditional or scoped requests to
// the Architect. All local clauses still pass through the native validator.
fn time_scale(s: &str) -> Option<f64> {
    match s {
        "normal speed"
        | "normal time"
        | "restore normal speed"
        | "restore normal time"
        | "back to normal speed"
        | "reset time scale"
        | "set time to normal" => return Some(1.),
        "slow time"
        | "slow time down"
        | "slow down time"
        | "slow motion"
        | "half speed"
        | "slow time to half speed" => return Some(0.5),
        "quarter speed" | "slow time to quarter speed" => return Some(0.25),
        "double speed" | "speed up time" | "speed time up" => return Some(2.),
        _ => {}
    }
    let (prefix, value) = [
        "slow time down to ",
        "slow down time to ",
        "slow time to ",
        "slow time ",
        "speed time up to ",
        "speed up time to ",
        "set time to ",
        "set the time scale to ",
        "set time scale to ",
        "time scale ",
        "time ",
    ]
    .into_iter()
    .find_map(|p| s.strip_prefix(p).map(|v| (p, v)))?;
    let raw = value
        .strip_suffix(" of normal speed")
        .or_else(|| value.strip_suffix(" of normal"))
        .unwrap_or(value);
    if let Some(rate) = percent(raw) {
        return Some(rate);
    }
    raw.strip_suffix(['x', '×'])
        .or_else(|| prefix.contains("scale").then_some(raw))?
        .trim()
        .parse()
        .ok()
}

fn gravity(s: &str) -> Option<f32> {
    match s {
        "half gravity" => return Some(0.5),
        "quarter gravity" => return Some(0.25),
        "double gravity" => return Some(2.),
        _ => {}
    }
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
    let raw = after.trim();
    let n = raw
        .strip_prefix("to")
        .or_else(|| raw.strip_prefix('='))
        .or_else(|| raw.strip_prefix("at"))
        .unwrap_or(raw)
        .trim();
    let value = percent(n).or_else(|| n.strip_suffix(['x', '×'])?.trim().parse().ok())? as f32;
    (0.0..=4.0).contains(&value).then_some(value)
}

// These actions can move the player or clear an entire recipe. Only
// accept a complete request, including when a cue owns its timing.
fn standalone(s: &str, depth: Depth) -> Option<(String, usize)> {
    let (verb, object) = s.split_once(' ')?;
    let (verb, object) = match verb {
        "build" | "make" | "create" | "invent" => (
            "build",
            object
                .strip_prefix("a ")
                .or_else(|| object.strip_prefix("an "))
                .unwrap_or(object),
        ),
        _ => (verb, object.strip_prefix("the ").unwrap_or(object)),
    };
    let (code, weight) = match (verb, object) {
        ("use", "spectral lens") | ("split", "light") | ("add", "chromatic aberration") => {
            ("lens('spectral')", 0)
        }
        ("use", "clear lens") | ("clear", "lens") | ("remove", "chromatic aberration") => {
            ("lens('clear')", 0)
        }
        ("reset", "lens") => ("lens('reset')", 0),
        ("build" | "raise", "mountains" | "mountain range") => (
            "landscape({relief:1.65});mountains({spacing:59,ruggedness:.86})",
            2,
        ),
        ("build" | "raise", "hills" | "rolling hills") => (
            "landscape({relief:.76});mountains({spacing:76,ruggedness:.11})",
            1,
        ),
        ("flatten", "hills" | "mountains") => ("landscape({relief:0});mountains({ranges:[]})", 1),
        ("fold", "city") => ("fold()", 3),
        ("unfold", "city") => ("unfold()", 1),
        ("open", "a portal") | ("build", "portal" | "looping corridor")
            if depth == Depth::Hotel =>
        {
            ("portal([0,2,0],[0,7.8,180])", 3)
        }
        ("clear", "portals") => ("clearPortals()", 1),
        ("build", "mezzanine" | "mirrored ballroom" | "upside down ballroom")
            if depth == Depth::Hotel =>
        {
            ("mezzanine(true)", 3)
        }
        ("clear", "mezzanine" | "mirrored ballroom") => ("mezzanine(false)", 1),
        ("climb", "red stairs" | "mezzanine") => ("roam('mezzanine')", 1),
        ("build", "endless staircase" | "endless stairs" | "stairs") => ("stairs()", 3),
        ("clear", "stairs") => ("clearStairs()", 1),
        ("build", "möbius strip" | "mobius strip") => ("mobius()", 3),
        ("clear", "möbius strip" | "mobius strip") => ("clearMobius()", 1),
        ("build", "fifth lift" | "impossible hotel" | "looping hotel") => ("fifthLift()", 3),
        ("clear", "fifth lift" | "impossible hotel" | "looping hotel") => ("clearLift()", 1),
        ("build", "three galleries" | "gravity galleries") => ("strata()", 3),
        ("clear", "three galleries" | "gravity galleries") => ("clearStrata()", 1),
        ("build", "water loop") => ("waterLoop()", 3),
        ("reverse", "water") => ("reverseWater()", 1),
        ("clear", "water loop") => ("clearWaterLoop()", 1),
        ("clear", "moving objects") => ("clearMotion()", 1),
        ("reset", "environment") => ("resetEnvironment()", 1),
        ("build", vehicle) => {
            let kind @ ("train" | "car" | "tank") = vehicle.strip_suffix(" on the street")? else {
                return None;
            };
            return Some((format!("animate('Street {kind}','{kind}','street')"), 2));
        }
        _ => return None,
    };
    Some((code.into(), weight))
}

/// Puts anamorphic glass in front of the dream, or takes it off. The film it is named
/// after has a print of its own as well.
fn glass_request(s: &str) -> Option<&'static str> {
    const ON: [&str; 7] = [
        "turn on ",
        "switch on ",
        "switch to ",
        "use ",
        "add ",
        "give me ",
        "make it ",
    ];
    const OFF: [&str; 7] = [
        "turn off ",
        "switch off ",
        "take off ",
        "remove ",
        "disable ",
        "clear ",
        "no ",
    ];
    let after = |verbs: &[&str]| verbs.iter().find_map(|v| s.strip_prefix(v));
    let (on, named, lens) = match (after(&ON), after(&OFF)) {
        (Some(lens), _) => (true, true, lens),
        (_, Some(lens)) => (false, true, lens),
        _ => (!s.ends_with(" off"), false, s.trim_end_matches(" off")),
    };
    let lens = ["the ", "an ", "a "]
        .into_iter()
        .find_map(|article| lens.strip_prefix(article))
        .unwrap_or(lens);
    let (glass, what) = lens.split_once(' ').unwrap_or((lens, ""));
    if !matches!(what, "" | "lens" | "lenses" | "glass" | "look" | "optics") {
        return None;
    }
    Some(match (glass, on) {
        ("anamorphic", true) => "lens('anamorphic')",
        ("anamorphic", false) => "lens('spherical')",
        ("spherical", true) if !what.is_empty() => "lens('spherical')",
        // Without more words, a verb asks for the man himself.
        ("batman", true) if what.is_empty() && named => return None,
        ("batman", true) => "lens({style:'sodium',anamorphic:1})",
        ("batman", false) => "lens({style:'natural',anamorphic:0})",
        _ => return None,
    })
}

// Straightforward faults and repairs are immediate. Unfamiliar conditions,
// negation and compound requests still go to the Architect intact.
fn film_request(s: &str) -> Option<&'static str> {
    let s = s.replace('’', "'");
    let (action, consequence) = s.split_once(" so ").unwrap_or((&s, ""));
    if !consequence.is_empty()
        && !matches!(
            consequence,
            "the photo fails"
                | "the picture fails"
                | "the camera won't work"
                | "when they try to take a photo it doesn't work"
                | "when they try to take a picture it doesn't work"
        )
    {
        return None;
    }
    let mut object = false;
    let mut jam = None;
    for word in action.trim_end_matches(',').split_whitespace() {
        match word {
            "camera" | "camera's" | "film" | "shutter" => object = true,
            "jam" | "jams" | "jammed" | "break" | "breaks" | "broken" | "ruin" | "ruined"
            | "spoil" | "spoiled" | "sabotage" | "damage" | "malfunction" | "fails" | "fail"
                if jam.is_none() =>
            {
                jam = Some(true)
            }
            "repair" | "reload" | "replace" | "fix" | "restore" | "unjam" | "fresh" | "working"
                if jam.is_none() =>
            {
                jam = Some(false)
            }
            "ada's" | "photographer's" | "the" | "in" | "on" | "a" | "roll" | "of" | "make"
            | "have" | "be" | "is" | "gets" | "get" | "put" | "new" | "again" => {}
            _ => return None,
        }
    }
    match (object, jam?) {
        (true, true) => Some("jamCamera()"),
        (true, false) if consequence.is_empty() => Some("reloadCamera()"),
        _ => None,
    }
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
    pub(crate) fn check_landscape(&self, mood: &Mood) -> Result<()> {
        let terrain = &mood.environment.landscape;
        let site = self.hotel.footprint_site();
        let old = &self.mood.environment.landscape;
        use dream_scenery::vista::Bridges;
        let forced = |style| matches!(style, Bridges::Stone | Bridges::Garden);
        let layout = terrain.crossings != old.crossings;
        let seeded = terrain.crossings.is_empty()
            && forced(terrain.bridges)
            && (terrain.bridges != old.bridges || layout);
        if terrain.districts.is_empty() && !layout && !seeded {
            return terrain.fit(site).map_err(anyhow::Error::msg);
        }
        let view = crate::environment::survey(self.hotel.seed, site, terrain)
            .map_err(anyhow::Error::msg)?;
        let spans = || view.parcels.iter().filter(|p| p.kind == "bridge");
        ensure!(
            !seeded || spans().next().is_some(),
            "No safe crossing here. Use a wider river with two exposed banks."
        );
        if layout {
            for (i, span) in terrain.crossings.iter().enumerate() {
                let number = i as u32 + 1;
                ensure!(
                    !forced(span.style) || spans().any(|p| p.key == number),
                    "No room for bridge.{number} at x={}. Leave space between bridges and choose two exposed banks away from the tracks.",
                    span.x
                );
            }
        }
        let prior = &old.districts;
        for order in terrain.districts.iter().filter(|s| !prior.contains(s)) {
            ensure!(
                view.parcels
                    .iter()
                    .any(|g| order.matches(g.kind, g.key, g.base)),
                "No matching {} in this selection. Aim at an existing object, widen the radius or use a whole group.",
                order.target
            );
        }
        Ok(())
    }

    pub fn replan(&mut self) {
        let Ok(nav) = self.world.routes(&self.hotel) else {
            return;
        };
        self.install_routes(nav);
    }
    pub(crate) fn install_routes(&mut self, nav: Routes) {
        let foot = crate::navigation::FOOT_RADIUS;
        let old_player_ground = self.nav.support_floor(self.camera.p, self.feet, foot);
        let old_guest_grounds: [f32; crate::wardrobe::CAST] = std::array::from_fn(|i| {
            self.nav
                .support_floor(self.people[i].pos, self.people[i].floor, foot)
        });
        self.nav = nav;
        let new_player_ground = self.nav.support_floor(self.camera.p, self.feet, foot);
        if (self.feet <= old_player_ground + 1e-4
            && self.lift == 0.
            && self.feet - new_player_ground <= STEP_DOWN)
            || self.feet < new_player_ground
        {
            let next = new_player_ground.min(self.headroom(self.camera.p).max(0.));
            self.camera.eye += next - self.feet;
            self.feet = next;
            if self.lift < 0. {
                self.lift = 0.;
            }
        }
        for i in 0..self.people.len() {
            if self.people[i].frozen() {
                continue;
            }
            let pos = self.people[i].pos;
            let new_ground = self.nav.support_floor(pos, self.people[i].floor, foot);
            let limit = self.headroom_at(pos, new_ground, BODY_HEIGHT).max(0.);
            let a = &mut self.people[i];
            if (a.floor <= old_guest_grounds[i] + 1e-4
                && a.fall == 0.
                && a.floor - new_ground <= STEP_DOWN)
                || a.floor < new_ground
            {
                a.floor = new_ground.min(limit);
                if a.fall < 0. {
                    a.fall = 0.;
                }
            }
            if let Some(goal) = a.route.first().copied() {
                let start = self.party.route_origin(i).unwrap_or(pos);
                a.route = self
                    .nav
                    .path_3d(
                        self.nav.route_position(start, a.floor),
                        xz(goal, a.intent.goal_floor),
                    )
                    .unwrap_or_default();
            }
        }
        self.next_heat_route = self.time() + 0.72;
    }
    fn routes_match(&self, nav: &Routes) -> bool {
        let solids = self.hotel.solids.iter().copied().chain(
            self.world
                .stands
                .iter()
                .filter(|s| s.upright)
                .map(|s| Stand::solid(s.prop.at())),
        );
        nav.stairs == self.hotel.stairs
            && nav.matches_inputs(
                solids,
                &self.world.fire.hot,
                self.hotel.bounds,
                &self.hotel.portals,
            )
    }
    fn install_or_replan(&mut self, nav: Option<Routes>) {
        match nav {
            Some(nav) if self.routes_match(&nav) => self.install_routes(nav),
            None if self.routes_match(&self.nav) => {}
            _ => self.replan(),
        }
    }
    pub fn rebuild(&mut self) {
        let next = self.staged_hotel(&self.mood);
        if let Err(reason) = self.world.apply(&next, &self.hotel.solids) {
            self.signal(&reason.to_string());
            return;
        }
        self.hotel = next;
        self.replan();
    }
    pub fn fire_response(&mut self) {
        self.mood.fire = self.flame_origin().is_some();
        self.mood.fire_site = self.flame_site();
        if !self.routes_match(&self.nav) {
            self.replan();
        } else {
            self.next_heat_route = self.time() + 0.72;
        }
        let line = if self.mood.fire {
            let blatant = self.subject().is_some_and(|i| {
                self.sight_of_player(i)
                    && self.flame_origin().is_some_and(|p| {
                        self.people[i].pos.distance(p.xz()) < 2.5 && self.sees(i, p.xz(), 0.35)
                    })
            });
            self.shock_subject(blatant);
            self.hold("Guests are evacuating.");
            self.evacuate(true);
            "Fire! Guests are evacuating."
        } else {
            let now = self.time();
            for (i, a) in self.people.iter_mut().enumerate() {
                if a.hunter.is_none() && !a.frozen() && a.activity.starts_with("Escaping") {
                    a.direct(vec![], "Catching my breath", now + 1.2 + (i % 8) as f32);
                }
            }
            "The fire is out. Guests can return."
        };
        self.record("Reception", line);
        self.signal(line);
        self.say(line, 4.);
    }
    pub(crate) fn restage(&self, w: &Mood) -> bool {
        self.mood.gravity != w.gravity
            || self.mood.environment.mezzanine != w.environment.mezzanine
            || self.mood.environment.portals != w.environment.portals
            || self.mood.props.len() != w.props.len()
            || self
                .mood
                .props
                .iter()
                .zip(&w.props)
                .any(|(p, q)| !p.same_body(q))
            || self.mood.fixes != w.fixes
            || self.mood.balcony != w.balcony
            || self.mood.cuts != w.cuts
            || self.mood.breaches != w.breaches
    }
    pub(crate) fn staged_hotel(&self, w: &Mood) -> Hotel {
        let mut h = self.hotel.restage(&self.dream, w, &self.set);
        h.resume_chairs(self.step_no, &w.props);
        h.resume_service(self.step_no);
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
    pub(crate) fn check_solid_budget(&self, h: &Hotel) -> Result<()> {
        // JoltBridge reserves 4,096 slots. Leave enough for all five tapers
        // per stand and both the outgoing and incoming dynamic props.
        ensure!(
            h.solids.len().max(self.hotel.solids.len())
                + 6 * (h.stands.len() + self.world.stands.len())
                + h.loose.len()
                + self.world.bodies.len()
                <= 4096,
            "Too many solid objects for the hotel."
        );
        Ok(())
    }
    fn candidate(&self, w: &Mood) -> Result<(Hotel, Option<Routes>)> {
        crate::portal::validate(&w.environment.portals, self.hotel.bounds)
            .map_err(anyhow::Error::msg)?;
        let h = self.staged_hotel(w);
        h.fixtures.validate()?;
        self.check_solid_budget(&h)?;
        sites::check_supports(self, &h, w)?;
        let is_upright = |p: &Prop| {
            !self
                .world
                .stands
                .iter()
                .any(|s| s.prop.same_body(p) && !s.upright)
        };
        for (j, p) in h.stands.iter().enumerate() {
            if !is_upright(p) {
                continue;
            }
            ensure!(
                !h.stands[..j].iter().any(|q| p.at().distance(q.at()) < 0.60),
                "Leave space for the candelabra."
            );
        }
        let upright_stands = || {
            h.stands
                .iter()
                .filter(|&p| is_upright(p))
                .map(|p| Stand::solid(p.at()))
        };
        let built = if self.nav.stairs == h.stairs
            && self.nav.matches_static(
                h.solids.iter().copied().chain(upright_stands()),
                h.bounds,
                &h.portals,
            ) {
            None
        } else {
            let mut solids = Vec::with_capacity(h.solids.len() + h.stands.len());
            solids.extend_from_slice(&h.solids);
            solids.extend(upright_stands());
            Some(
                Routes::linked(solids, &self.world.fire.hot, h.bounds, &h.portals)?
                    .with_stairs(&h.stairs),
            )
        };
        let nav = built.as_ref().unwrap_or(&self.nav);
        crate::portal::approaches(&w.environment.portals, nav)?;
        let fits = |p, feet, radius| {
            // The ground checks reserve a way down. On a deck, reject only
            // new contacts so an unchanged overhang can't veto a distant edit.
            let new_contact = |s: &Solid| {
                s.hits(p, feet, radius)
                    && !self
                        .nav
                        .solids
                        .iter()
                        .any(|old| old.center == s.center && old.size == s.size)
            };
            h.portals
                .iter()
                .flat_map(crate::portal::Pair::doors)
                .all(|door| !door.blocks(p, feet))
                && (feet == 0. || built.is_none() || !nav.solids.iter().any(new_contact))
        };
        let foot = crate::navigation::FOOT_RADIUS;
        let support = nav.support_floor(self.camera.p, self.feet, foot);
        let player_feet = self.feet.max(support);
        ensure!(
            nav.player(self.camera.p, support)
                && player_feet <= self.headroom(self.camera.p)
                && (player_feet <= self.feet || nav.player(self.camera.p, player_feet))
                && fits(self.camera.p, player_feet, 0.22),
            "Move out of that space before changing it."
        );
        // The body stays in this room even while the view roams outside.
        ensure!(
            built.is_none()
                || !Routes::loses_exit(
                    self.camera.p,
                    |q| self.nav.player(q, self.feet),
                    |q| nav.player(q, self.feet)
                ),
            "Leave a way out around your body before changing this space."
        );
        let now = self.time();
        for (i, a) in self.people.iter().enumerate() {
            if !self.set.present[i] {
                continue;
            }
            if self.party.guest_clear_or_yield(
                i,
                &h,
                nav,
                a.pos,
                a.floor,
                self.camera.p,
                now,
                w.environment.mezzanine,
                a.intent.circle(a.pos).is_some(),
            ) {
                continue;
            }
            let guest_floor = a.floor.max(nav.support_floor(a.pos, a.floor, foot));
            ensure!(
                fits(a.pos, guest_floor, 0.33)
                    && (guest_floor <= a.floor
                        || (guest_floor <= self.headroom_at(a.pos, guest_floor, BODY_HEIGHT)
                            && nav.body_clear(a.pos, guest_floor, 0.33)))
                    && ((guest_floor > Solid::STEP_OVER
                        && nav.body_clear(a.pos, guest_floor, 0.33))
                        || nav.clear_static(a.pos)
                        || (!self.nav.clear_static(a.pos) && nav.player(a.pos, 0.))),
                "Someone is standing there. Choose a clear spot."
            );
        }
        Ok((h, built))
    }
    /// The room keeps moving while the Architect composes an object.
    /// Only an independent new item can slide around an occupant. Preserve
    /// authored groups, restorations, structural edits and explicit scripts.
    pub fn accommodate(&self, change: &mut Change) -> Result<Option<String>> {
        let old = &self.mood;
        let w = &mut change.w;
        if matches!(change.placement, crate::data::Placement::Fitted)
            || w.props.len() != old.props.len() + 1
            || !w.props.starts_with(&old.props)
            || w.removed != old.removed
            || old.fixes != w.fixes
            || old.cuts != w.cuts
            || old.breaches != w.breaches
            || old.balcony != w.balcony
            || change.edits.iter().any(|e| {
                !matches!(
                    e,
                    Edit::Roam { .. } | Edit::Wield { .. } | Edit::Equip { .. }
                )
            })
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
            || p.loose.is_some()
            || p.design.as_ref().is_some_and(|d| d.suspended)
        {
            return Ok(None);
        }
        let origin = p.at();
        let craft = p.design.is_some();
        let movable = self.nav.clear(origin);
        if !movable && !craft {
            return Ok(None);
        }
        let mut blocks = self.hotel.footprint(p);
        self.reserve_mounts(&w.environment.motion, old.props.len(), &mut blocks)?;
        if blocks.is_empty() {
            return Ok(None);
        }
        // An occupied pivot may be the open centre of an archway. Only
        // slide an unobstructed pivot over a continuous walkable segment.
        let rings = if movable { 12 } else { 0 };
        let offsets = (0..=rings)
            .flat_map(|ring| {
                let radius = ring as f32 * 0.15;
                let count = if ring == 0 { 1 } else { 8 + 4 * ring };
                (0..count)
                    .map(move |i| heading(i as f32 * std::f32::consts::TAU / count as f32) * radius)
            })
            .filter(|&d| d == Vec2::ZERO || self.nav.straight(origin, origin + d));
        let mut reserved = self.other_mounts(&w.environment.motion, &[old.props.len()])?;
        reserved.extend(
            self.world
                .bodies
                .iter()
                .map(crate::dynamics::Loose::reservation_solid),
        );
        let Some(d) = self.fit_positions(&blocks, craft, offsets, &reserved) else {
            bail!(
                "No safe space within 1.8 m. Place it on open ground where everyone can still get out."
            )
        };
        if d == Vec2::ZERO {
            return Ok(None);
        }
        let q = origin + d;
        p.x = q.x;
        p.z = q.y;
        for m in &mut w.environment.motion {
            m.shift_mount(old.props.len(), xz(q - origin, 0.));
        }
        Ok(Some(format!(
            "Placed the {} at x={:.2}, z={:.2} to leave room to walk.",
            p.name(),
            p.x,
            p.z
        )))
    }

    pub fn rule(&mut self, source: &str, weight: usize) -> Result<String> {
        self.execute_rule(source, weight, None)
            .map(|(line, _)| line)
    }
    // These checks depend on the current layer, not on when the order
    // will fire. Enforce them before committing any part of a compound edit.
    pub(crate) fn check_layer_rule(&self, change: &Change) -> Result<()> {
        let Change {
            w,
            direction,
            lamp,
            edits,
            moves,
            ..
        } = change;
        self.check_spot_cast(w)?;
        for edit in edits {
            if let Edit::Grip { slot } = *edit {
                ensure!(
                    !edits.iter().any(|e| matches!(e, Edit::Roam { .. })),
                    "Pick up the item after arriving."
                );
                ensure!(
                    w.props.get(slot).is_some_and(|p| p.loose.is_some()),
                    "That object is gone."
                );
            }
        }
        ensure!(
            lamp.is_none() || self.set.depth == Depth::Archive,
            "There is no safelight in this room."
        );
        if let Some(room) = self.set.room() {
            ensure!(
                direction.is_none()
                    && self.mood.environment.mezzanine == w.environment.mezzanine
                    && self.mood.balcony == w.balcony
                    && self.mood.cuts == w.cuts
                    && self.mood.breaches == w.breaches,
                "That changes the hotel. Only this layer can change here."
            );
            ensure!(
                w.props.iter().all(|p| room.contains(p.at().into())),
                "Place the object on this floor."
            );
            let pending = match &change.placement {
                crate::data::Placement::Pending(slots) => slots.as_slice(),
                _ => &[],
            };
            for (slot, p) in w.props.iter().enumerate() {
                if p.loose.is_none() || pending.contains(&slot) {
                    continue;
                }
                let unchanged = self.mood.props.iter().any(|q| {
                    q.asset == "custom"
                        && q.design == p.design
                        && q.finish == p.finish
                        && q.loose == p.loose
                        && q.at() == p.at()
                });
                if !unchanged {
                    let (lo, hi) = crate::dynamics::loose::prop_world_xz_bounds(p)?;
                    ensure!(
                        room.contains([lo.x, lo.y]) && room.contains([hi.x, hi.y]),
                        "Place the object on this floor."
                    );
                }
            }
            for e in edits {
                if let Edit::Ignite { x, z, y, .. } = e
                    && self.world.flight.contact == Some(vec3(*x, *y, *z))
                {
                    continue;
                }
                if let Edit::Ignite { x, z, .. } | Edit::Soak { x, z, .. } = e {
                    ensure!(room.contains([*x, *z]), "Outside the room");
                }
            }
        }
        let lives = self.projected_lives(edits)?;
        for m in moves {
            ensure!(
                self.location(&m.destination).is_some()
                    && NAMES
                        .iter()
                        .position(|&s| s == m.who)
                        .is_none_or(|i| lives[i]),
                "Call a person and a destination in this scene."
            );
        }
        Ok(())
    }

    pub(crate) fn apply_recipe(
        &mut self,
        change: Change,
        _weight: usize,
        replay: Option<crate::history::Replay>,
    ) -> Result<(Stage, String, i32)> {
        ensure!(self.r.outcome == 0, "The dream is over.");
        self.check_layer_rule(&change)?;
        self.check_optics(&change.edits, None)?;
        // At release the player can be in another place and facing another
        // way. Only test reach and line of sight against that live scene.
        for edit in &change.edits {
            if let Edit::Grip { slot } = *edit {
                self.check_grip(&change.w, slot)?;
            }
        }
        let Change {
            mut w,
            edits,
            moves,
            direction,
            train,
            picture,
            lamp,
            deferred,
            ..
        } = change;
        ensure!(deferred.is_none(), "Schedule this through the Architect.");
        if replay.is_some() {
            self.restore_service_flights(&mut w);
        }
        let stage = self.restage(&w).then(|| self.candidate(&w)).transpose()?;
        // A motion edit can enlarge the swept volume on a table without
        // rebuilding any static geometry.
        if stage.is_none() && self.mood.environment.motion != w.environment.motion {
            sites::check_supports(self, &self.hotel, &w)?;
        }
        let poses = replay.as_ref().map_or(&[][..], |r| &r.poses);
        let fleet = self.prepare_fleet_with(&w, stage.as_ref().map(|s| &s.0), poses)?;
        let final_fleet = fleet.as_ref().unwrap_or(&self.fleet);
        let mut landing = self.prepare_excursion(&edits, &w, final_fleet)?;
        self.check_flight(&edits, landing.as_ref(), None)?;
        // A new walker has no prior contacts, even when the fleet is unchanged.
        if final_fleet.active()
            && let Some(trip) = &mut landing
            && let Some(at) = trip.motion_feet(&trip.surface, self.time())
        {
            let floor = final_fleet.landing_floor(at).unwrap_or(at.y).max(at.y);
            ensure!(
                !final_fleet.blocked(trip.camera.p, floor),
                "Choose a landing clear of moving objects."
            );
            trip.feet += floor - at.y;
            trip.camera.eye += floor - at.y;
        }
        if let Some(next) = &fleet {
            self.check_fleet(next, &edits, landing.as_ref())?;
        }
        if final_fleet.active()
            && (stage.as_ref().is_some_and(|s| s.1.is_some()) || fleet.is_some())
        {
            let room = stage
                .as_ref()
                .and_then(|s| s.1.as_ref())
                .unwrap_or(&self.nav);
            self.check_exits(final_fleet, room)?;
        }
        if w.environment.landscape != self.mood.environment.landscape {
            self.check_landscape(&w)?;
            if replay.is_some()
                && let Some(trip) = &self.excursion
            {
                let view = crate::environment::survey(
                    self.hotel.seed,
                    self.hotel.footprint_site(),
                    &w.environment.landscape,
                )
                .map_err(anyhow::Error::msg)?;
                ensure!(
                    trip.can_restore(view, self.time()),
                    "Step clear before restoring this landscape."
                );
            }
        }
        ensure!(
            self.alive(0) || !edits.iter().any(|e| matches!(e, Edit::Hem { .. })),
            "Mira isn't here."
        );
        self.check_film_edit(&edits)?;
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
            self.picture_cast(method)?;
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
        // Witnesses remember the spot where the object actually changed,
        // including when a rolling prop has left its original support.
        let prior: Vec<_> = self
            .world
            .bodies
            .iter()
            .filter(|b| !b.persistent)
            .map(|b| (b.prop.instance.clone(), b.center().xz()))
            .collect();
        let previous = |p: &crate::data::Prop| {
            prior
                .iter()
                .find(|(id, _)| std::sync::Arc::ptr_eq(id, &p.instance))
                .map_or(p.at(), |(_, at)| *at)
        };
        let mut facts = crate::perception::Changes::default();
        let mut skipped = Vec::new();
        let overheard_before = self.subject().is_some_and(|i| self.overheard(i));

        if let Some((h, nav)) = stage {
            if self.mood.fixes != w.fixes {
                self.hotel
                    .fixtures
                    .report_changes(&h.fixtures, &mut facts)?;
            }
            self.world.apply(&h, &self.hotel.solids)?;
            self.hotel = h;
            self.install_or_replan(nav);
        }
        if let Some(fleet) = fleet {
            self.fleet = fleet;
        }
        if self.mood.environment.fold != w.environment.fold {
            self.curvature.retarget(w.environment.fold, self.time());
        }
        let was_sealed = self.has_sealed_safe();
        let old = std::mem::replace(&mut self.mood, w);
        let global_shock = !old.dark && self.mood.dark
            || self.mood.environment.fold.is_some()
                && old.environment.fold != self.mood.environment.fold
            || (old.gravity - 1.).abs() < 0.5 && (self.mood.gravity - 1.).abs() >= 0.5
            || old.weather().lightning == 0. && self.mood.weather().lightning > 0.;
        let breach =
            old.cuts.len() < self.mood.cuts.len() || old.breaches.len() < self.mood.breaches.len();
        self.reconcile_party_after_edit(&old);
        self.track_fire(0.);
        let now = self.time();
        for a in &mut self.people {
            if !a.frozen() && a.intent.interrupt_missing_station(&self.mood) {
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
        if old.breaches != self.mood.breaches {
            let current = &self.mood.breaches;
            let panels = old
                .breaches
                .iter()
                .chain(current)
                .filter(|b| old.breaches.contains(b) != current.contains(b))
                .map(|b| b.panel)
                .collect();
            let opened = current.iter().any(|b| !old.breaches.contains(b));
            facts.group(
                panels,
                if opened {
                    "The partition breaks open."
                } else {
                    "The partition is restored."
                }
                .into(),
            );
            facts.impact(Impact::Odd);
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
            facts.impact(Impact::Odd);
        }
        if old.environment != self.mood.environment {
            // The renderer owns the exterior. Do not touch the physics world,
            // guest routes, fallen stands or ongoing events for a sky edit.
            let new = &self.mood.environment;
            if old.environment.mezzanine != new.mezzanine {
                let note = if new.mezzanine {
                    if self.excursion.is_none()
                        && crate::mezzanine::inside(self.camera.p)
                        && self.optical_power() == 1.
                        && self.camera.pitch.abs() < 0.16
                    {
                        self.camera.pitch = 0.289;
                    }
                    "Another ballroom opens overhead. Press E at the red stair left of the garden."
                } else {
                    "The upper ballroom folds away."
                };
                facts.at(crate::mezzanine::MOUTH, 2., note.into());
                facts.impact(Impact::Impossible);
            }
            let prev = &old.environment;
            let terrain = &new.landscape;
            let before = &prev.landscape;
            let focus = new
                .landmark_focus(prev)
                .or_else(|| {
                    let selection = terrain
                        .districts
                        .iter()
                        .find(|s| !before.districts.contains(s))?;
                    if let Some([x, z, _]) = selection.area {
                        return Some(vec2(x, z));
                    }
                    if !selection.target.contains('.') {
                        return None;
                    }
                    let view = crate::environment::survey(
                        self.hotel.seed,
                        self.hotel.footprint_site(),
                        terrain,
                    )
                    .ok()?;
                    view.parcels
                        .iter()
                        .find(|p| selection.matches(p.kind, p.key, p.base))
                        .map(|p| p.base)
                })
                .or_else(|| {
                    terrain
                        .brushes
                        .iter()
                        .find(|b| !before.brushes.contains(b))
                        .map(|m| vec2(m.x, m.z))
                });
            if new.lens != prev.lens {
                facts.private(
                    if new.lens.glass(false) > prev.lens.glass(false) {
                        "The edges of the room go soft and the lamps grow tall."
                    } else if new.lens.prism > prev.lens.prism {
                        "Lights split into bands of colour."
                    } else if new.lens.prism < prev.lens.prism {
                        "The colours come back into focus."
                    } else {
                        "The light changes in your eyes."
                    }
                    .into(),
                );
            }
            if new.motion != prev.motion {
                self.fleet.observations(&mut facts, &prev.motion);
            }
            if new.landscape != prev.landscape
                || new.fold != prev.fold
                || new.sky != prev.sky
                || new.shower != prev.shower
                || new.stairs != prev.stairs
                || new.mobius != prev.mobius
                || new.strata != prev.strata
                || new.lift != prev.lift
                || new.cascade != prev.cascade
            {
                facts.exterior(focus, new.describe(prev));
                facts.impact(new.impact(prev));
            }
            if prev.portals != new.portals {
                for pair in new.portals.iter().filter(|p| !prev.portals.contains(p)) {
                    facts.group(
                        pair.doors().map(|d| d.p).to_vec(),
                        "Two doorways now look into one another.".into(),
                    );
                    facts.impact(Impact::Impossible);
                }
                for pair in prev.portals.iter().filter(|p| !new.portals.contains(p)) {
                    facts.group(
                        pair.doors().map(|d| d.p).to_vec(),
                        "The linked doors close.".into(),
                    );
                }
            }
            if prev.sky.daylight != new.sky.daylight {
                facts.push(
                    if new.sky.daylight > prev.sky.daylight {
                        "Daylight spills into the room."
                    } else {
                        "The light fades."
                    }
                    .into(),
                );
            }
        }
        if old.time_scale != self.mood.time_scale {
            // Everyone in the dream experiences the same passing seconds.
            let rate = self.mood.time_scale;
            facts.private(if rate == 1. {
                "Time is back to normal.".into()
            } else {
                format!("Time runs at {rate}× in this dream.")
            });
        }
        if old.gravity != self.mood.gravity {
            facts.push(format!("Gravity is now {:.1}%.", self.mood.gravity * 100.));
        }
        // Nothing may flash over the moment the water falls.
        let fell = old.water.is_some() && self.mood.water.is_none();
        if old.water != self.mood.water {
            let (at, line, impact) = self.water_turned(&old.water);
            facts.at(at, 1.1, line);
            facts.impact(impact);
        }
        if crate::spotlight::changed(&old, &self.mood) {
            facts.push(if self.scene_lights()[0].is_none() {
                "The spotlight fades.".into()
            } else {
                "The stage lighting changes.".into()
            });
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
        if old.snow != self.mood.snow
            && self.mood.environment.shower.is_none()
            && old.environment.shower.is_none()
        {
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
        let mut added = Vec::new();
        for p in &self.mood.props {
            if let Some(i) = removed.iter().position(|q| p.same_body(q)) {
                let before = removed.swap_remove(i);
                if before.mechanism != p.mechanism || !before.same_contact(p) {
                    let line = match (&before.mechanism, &p.mechanism) {
                        (_, Some(m)) => format!("{} · {}", p.name(), m.label),
                        (_, None) => format!("{} no longer responds.", p.name()),
                    };
                    facts.private(line);
                }
            } else {
                added.push(p);
            }
        }
        // Immediate motion may last a fraction of a second. Keep the
        // cluster readable through the edit's spectral flash.
        let mut launch_center = glam::Vec3::ZERO;
        let mut launches = 0;
        let mut bait = false;
        for p in added {
            if let Some(i) = self.subject()
                && self.sees(i, p.at(), p.extent())
                && p.name().split(|c: char| !c.is_alphabetic()).any(|word| {
                    matches!(
                        word.to_ascii_lowercase().as_str(),
                        "case"
                            | "keepsake"
                            | "watch"
                            | "portrait"
                            | "recorder"
                            | "microphone"
                            | "ring"
                            | "key"
                            | "camera"
                            | "butterfly"
                            | "hourglass"
                            | "chessboard"
                            | "king"
                            | "wheel"
                            | "rings"
                            | "lyre"
                    )
                })
            {
                bait = true;
            }
            if p.loose.is_some()
                && !removed.iter().any(|q| p.same_rigid_body(q))
                && let Some(center) = self.world.location(p)
            {
                launch_center += center;
                launches += 1;
            }
            if let Some(i) = removed
                .iter()
                .position(|q| std::sync::Arc::ptr_eq(&q.instance, &p.instance))
                .or_else(|| {
                    removed.iter().position(|q| {
                        q.asset == p.asset && q.design == p.design && q.house == p.house
                    })
                })
            {
                let old = removed.swap_remove(i);
                let from = previous(&old);
                let to = self.world.location(p).map_or(p.at(), |v| v.xz());
                let action = if from == to { "changes" } else { "moves" };
                facts.group(vec![from, to], format!("The {} {action}.", p.name()));
            } else {
                if p.asset == "dragon" {
                    alarms.push(p.at());
                }
                facts.appeared(
                    self.world.location(p).map_or(p.at(), |v| v.xz()),
                    p.extent(),
                    p.name(),
                    p.support.as_ref().and_then(|s| s.name(&self.mood)),
                );
                facts.impact(if p.asset == "dragon" {
                    Impact::Impossible
                } else if p.extent() >= 1. || p.design.is_some() {
                    Impact::Odd
                } else {
                    Impact::Ordinary
                });
            }
        }
        for p in removed {
            facts.at(previous(&p), 0., format!("The {} disappears.", p.name()));
            if p.extent() >= 1. {
                facts.impact(Impact::Odd);
            }
        }
        self.rebase_service();
        for edit in edits {
            match edit {
                // Damage is projected in panel space before recording history.
                Edit::Fracture { .. } => {}
                Edit::Launch { payload } => self.launch(*payload, &mut facts),
                Edit::Blast { wave } => self.detonate(wave, &mut facts),
                Edit::Impulse { push } => {
                    if !self.apply_impulse(push, &mut facts) {
                        skipped.push("Nothing here can move that way.");
                    }
                }
                Edit::Grip { slot } => {
                    if self.grip_new_body(slot) {
                        facts.private("Q drops it. Click or V to throw.".into());
                    } else {
                        skipped.push("Couldn't pick it up.");
                    }
                }
                Edit::Magnify { power, who, point } => {
                    let target = if let Some(name) = who {
                        Some(self.lens_target(self.guest_id(&name)?))
                    } else {
                        point.map(glam::Vec3::from)
                    };
                    if target.is_none() && power == self.optical_power() {
                        skipped.push("The lens is already at that setting.");
                    } else {
                        self.adjust_optics(power, target);
                        facts.private(if power > 1. {
                            format!("{} view. Esc to lower.", self.lens_label())
                        } else {
                            "Lens lowered.".into()
                        });
                    }
                }
                Edit::Wield { blueprint } => {
                    self.release_grip();
                    facts.private(
                        self.equipment
                            .wield(blueprint.prepared.expect("validated handheld")),
                    );
                }
                Edit::Equip { tool } => {
                    self.release_grip();
                    if let Some(receipt) = self.equipment.equip(tool) {
                        facts.private(receipt);
                    } else {
                        skipped.push("You already have that in hand.");
                    }
                }
                Edit::Affect { who, effect } => {
                    let i = self.guest_id(&who)?;
                    if let Err(reason) = self.affect(i, effect, &mut facts) {
                        skipped.push(reason);
                    }
                }
                Edit::Stasis { who, mode } => {
                    let i = self.guest_id(&who)?;
                    if let Err(reason) = self.apply_stasis(i, mode, &mut facts) {
                        skipped.push(reason);
                    }
                }
                Edit::Roam { target, .. } => {
                    if target == "inside" {
                        if self.return_inside() {
                            facts.private_at(self.camera.p, "Back inside.".into());
                        } else {
                            skipped.push("You’re already inside.");
                        }
                    } else if let Some(trip) = landing.take() {
                        self.release_grip();
                        self.excursion = Some(trip);
                        self.cut_camera();
                        let label = match target.as_str() {
                            t if t.starts_with("watch/") => {
                                format!("You’re beside {}. E returns you to your body.", &t[6..])
                            }
                            "point" | "outside" => "You step into the view.".into(),
                            "bridge" => "You’re on the bridge.".into(),
                            "hinge" => "Walk toward the bend. E returns you to your body.".into(),
                            "lift" => "Take the gold arrows to 211. Blue leads back to 111.".into(),
                            "mezzanine" => {
                                "Follow the carpet up. E returns you to your body.".into()
                            }
                            "strata" => {
                                "Follow the carpet up the wall. E returns you to your body.".into()
                            }
                            "mobius" => {
                                "Walk straight on. The same clock comes back upside down.".into()
                            }
                            "cascade" => {
                                "Follow the ruby float. Q at the wheel reverses the flow.".into()
                            }
                            "stairs" => {
                                "Climb and turn right at each landing. E returns you to your body."
                                    .into()
                            }
                            "water" | "sea" | "lake" | "river" | "ocean" => {
                                "The water holds your weight.".into()
                            }
                            _ => format!("You step outside by the {target}."),
                        };
                        facts.private_at(self.camera.p, label);
                    }
                }
                Edit::Film { jammed } => {
                    use crate::photograph::Film;
                    let site = self.film_site().expect("validated camera");
                    match (self.set.film, jammed) {
                        (Film::Ready, true) => {
                            self.set.film = Film::Jammed;
                            facts.private_at(
                                site,
                                "The film is jammed. The next shot will fail.".into(),
                            );
                        }
                        (Film::Ready, false) => skipped.push("The camera already has fresh film."),
                        (_, true) => skipped.push("The film is already jammed."),
                        (state, false) => {
                            self.set.film = Film::Ready;
                            let line = "Fresh film slides into the camera.".into();
                            if state == Film::Stalled {
                                facts.at(site, 0.25, line);
                            } else {
                                facts.private_at(site, line);
                            }
                        }
                    }
                }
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
                Edit::Ignite { x, z, y, normal } => {
                    if self.light_surface(vec3(x, y, z), normal) {
                        facts.at(
                            vec2(x, z),
                            0.15,
                            format!("Fire breaks out in the {}.", self.area_label(vec2(x, z))),
                        );
                        facts.lasting(Impact::Odd);
                    } else {
                        skipped.push("The surface won't catch.");
                    }
                }
                Edit::Extinguish => {
                    if self.extinguish_all() {
                        facts.push("The fire is out.".into());
                    } else {
                        skipped.push("There is no fire to extinguish.");
                    }
                }
                Edit::RestoreCandles => {
                    let player = self.camera.p;
                    let people = &self.people;
                    // Two stands can close a doorway even when either alone fits.
                    let mut placed = Vec::new();
                    if self.world.restore(|p| {
                        let stand = Stand::solid(p);
                        if stand.blocks_player(player, 0.)
                            || people.iter().any(|a| stand.hits(a.pos, 0., 0.33))
                        {
                            return false;
                        }
                        placed.push(stand);
                        if self.nav.seals_player_in(player, |q| {
                            self.nav.player(q, 0.) && !placed.iter().any(|s| s.blocks_player(q, 0.))
                        }) {
                            placed.pop();
                            return false;
                        }
                        true
                    }) {
                        self.replan();
                        facts.push("The fallen candelabra reassemble.".into());
                    } else {
                        skipped.push("No fallen stand has room to reassemble.");
                    }
                }
                Edit::Sound { cue } => self.emit_sound(cue, &mut facts),
            }
        }
        if self.mood.fire != self.flame_origin().is_some() {
            self.fire_response();
        }
        self.mood.fire_site = self.flame_site();
        let mut staged = false;
        if let Some(direction) = direction {
            let called = direction.op == "stage";
            if let Some(line) = self.direct_show(direction) {
                staged = called;
                facts.push(line);
            } else {
                skipped.push("That event is not scheduled in the time left.");
            }
        }
        let mut gathered = false;
        for m in moves {
            if self.mood.fire {
                skipped.push("Guests are evacuating.");
                continue;
            }
            let count = self.gather(&m.who, &m.destination);
            gathered |= count > 0;
            if count == 0 {
                skipped.push("Nobody could reach an open spot for that call.");
            } else if NAMES.contains(&m.who.as_str()) {
                facts.push(format!("{} heads for the {}.", m.who, m.destination));
            } else {
                facts.push(format!("{count} guests head for the {}.", m.destination));
            }
        }
        self.follow_exterior();
        if already_held {
            const HELD: &str = "The last train is still held until you release it.";
            if facts.is_empty() && skipped.is_empty() {
                self.notice(Stage::Unchanged, HELD);
                return Ok((Stage::Unchanged, HELD.into(), 0));
            }
            skipped.push(HELD);
        }
        if facts.is_empty() {
            bail!("{}", skipped.first().unwrap_or(&"No visible change."));
        }
        // A collateral effect (a safe springing open in a blackout) is
        // distinct from visibly conjuring a prop under the dreamer's nose.
        let blatant = self.subject().is_some_and(|i| {
            self.sight_of_player(i)
                && facts
                    .sites()
                    .any(|(p, r)| self.people[i].pos.distance(p) < 2.5 && self.sees(i, p, r))
        });
        if !facts.is_only_announcement() && self.has_sealed_safe() {
            let safe_sites: Vec<Vec2> = facts.sites().map(|(p, _)| p).collect();
            let global_bend = self.mood.gravity < 0.65
                || (self.mood.time_scale - 1.).abs() > 0.15
                || self.mood.dark;
            self.maybe_breach_safe(&safe_sites, global_bend, &mut facts);
        }
        self.startle(&alarms);
        let sites: Vec<_> = facts.sites().take(8).collect();
        let (event, refundable) =
            self.observe(facts, true, replay.as_ref().is_none_or(|step| step.redo));
        if replay.is_none()
            && !self.mood.fire
            && let Some(i) = self.subject()
        {
            let local = sites.iter().any(|(p, r)| self.sees(i, *p, *r));
            let isolated = overheard_before && !self.overheard(i);
            if gathered && overheard_before && !isolated {
                self.dialogue.clearing_until = self.time() + 18.;
            }
            if global_shock
                || staged
                || bait
                || isolated
                || (breach && local)
                || (was_sealed && self.safe_opened && (local || self.set.memory.is_some()))
            {
                self.shock_subject(blatant);
            }
        }
        self.record("World", &event);
        self.save_frame();
        let stage = if skipped.is_empty() && replay.as_ref().is_none_or(|r| !r.mixed) {
            Stage::Applied
        } else {
            Stage::Partial
        };
        let mut result = std::iter::once(event.as_str())
            .chain(skipped)
            .collect::<Vec<_>>()
            .join(" ");
        // Only a committed change to the dreamer's room can resonate.
        // Replaying history, announcing snow or repeating a request cannot.
        if replay.is_none()
            && !self.mood.fire
            && (global_shock || staged || bait || self.mood.snow > old.snow)
            && let Some(idea) = self.inception()
            && let i = idea.host()
            && self.set.memory.is_some_and(|w| w.owner == i)
            && self.alive(i)
            && !self.people[i].frozen()
            && self.mind.cast[i].seed.is_some()
            && !self.mind.cast[i].has_trigger(Trigger::Resonance)
        {
            self.mind.cast[i].reinforce_seed(30, Trigger::Resonance);
            let line = format!("Julian turns his wedding ring. {}", self.conviction_hint(i));
            self.say(&line, 8.);
            result = format!("{line}  {result}");
        }
        if let Some(replay) = replay {
            result.insert_str(0, replay.prefix);
        }
        if !self.world.flight.physical
            && !fell
            && event != format!("Announcement — {}", self.mood.news)
        {
            let now = self.ui_tick();
            self.construction.flux.commit(now, &sites);
            if launches != 0 {
                self.construction
                    .flux
                    .reveal(now, (launch_center / launches as f32).to_array());
            }
        }
        self.notice_at(stage, &result, if fell { vec![] } else { sites });
        Ok((stage, result, refundable))
    }
    fn anchor(&self, dragon: bool, camera: Camera) -> Option<Vec2> {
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
            let forward = -heading(camera.yaw + offset);
            for range in if dragon {
                [6., 5., 4., 3.]
            } else {
                [3., 4., 5., 2.]
            } {
                let q = camera.p + forward * range;
                if q.x.abs() > 21. || q.y.abs() > 14. || !self.nav.clear(q) {
                    continue;
                }
                if dragon && self.hotel.dragons.iter().any(|p| p.p.distance(q) < 7.) {
                    continue;
                }
                if !dragon && self.people.iter().any(|a| a.pos.distance(q) < 1.45) {
                    continue;
                }
                if self.nav.line(xz(camera.p, 1.5), xz(q, 1.5)) {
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
        self.quick_effect_from(request, None)
    }
    pub(crate) fn quick_effect_from(
        &mut self,
        request: &str,
        aim: Option<&Aim>,
    ) -> Option<Result<String>> {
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
        if let Some(redo) = crate::history::command(full) {
            return Some(self.replay_edit(redo, full == "undo scenery"));
        }
        if let Some(rate) = time_scale(full)
            && self.mood.time_scale == rate
        {
            let line = format!("Time already runs at {rate}× in this dream.");
            self.notice(Stage::Unchanged, &line);
            return Some(Ok(line));
        }
        if let Some(g) = gravity(full)
            && self.mood.gravity == g
        {
            let line = format!("Gravity is already {:.1}%.", g * 100.);
            self.notice(Stage::Unchanged, &line);
            return Some(Ok(line));
        }
        if let Some(wish @ Some(_)) = crate::liquid::Wish::spoken(full)
            && wish == self.mood.water
        {
            let line = "The water already does that.";
            self.notice(Stage::Unchanged, line);
            return Some(Ok(line.into()));
        }
        let (code, weight) = match self.local_rule(full, aim)? {
            Ok(rule) => rule,
            Err(error) => return Some(Err(error)),
        };
        Some(self.rule(&code, weight))
    }
    pub(crate) fn local_rule(
        &self,
        full: &str,
        aim: Option<&Aim>,
    ) -> Option<Result<(String, usize)>> {
        if full.split(", ").flat_map(|s| s.split(" and ")).any(|s| {
            let s = s
                .trim()
                .trim_end_matches(',')
                .trim_start_matches("then ")
                .trim_start_matches("please ");
            crate::history::command(s).is_some()
        }) {
            return Some(Err(anyhow::anyhow!("Ask to undo or redo on its own.")));
        }
        if self.has_sealed_safe()
            && (full.contains("safe") || full.contains("vault") || full.contains("strongbox"))
            && [
                "open", "crack", "break", "blast", "blow", "unlock", "melt", "destroy", "smash",
                "remove",
            ]
            .iter()
            .any(|v| full.contains(v))
            && let Some(pos) = self.safe_position_3d()
        {
            let y = pos.y;
            return Some(Ok((
                format!(
                    "blast({{x:{:.2},y:{y:.2},z:{:.2}}},1.35,0.20)",
                    pos.x, pos.z
                ),
                2,
            )));
        }
        if let Some(edit) =
            crate::studies::recipe(self, full).or_else(|| standalone(full, self.set.depth))
        {
            return Some(Ok(edit));
        }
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
                "jamCamera" | "reloadCamera" => "camera",
                "carve" | "restoreWall" => "partition",
                "clearProps" | "undoRemoval" | "spawn" => "placement",
                other => other,
            };
            if kinds.iter().any(|k| k == slot) {
                return None;
            }
            kinds.push(slot.to_owned());
            if let Some(kind) = snippet.strip_prefix("spawn:") {
                if aim.map_or(self.excursion.is_some(), |a| a.projected)
                    || kinds.iter().any(|k| k == "roam")
                {
                    return None;
                }
                let camera = aim.map_or(self.camera, |a| a.camera);
                let Some(q) = self.anchor(kind == "dragon", camera) else {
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
        if let Some(rule) = self.personal_request(s) {
            return Some(rule);
        }
        if let Some(rate) = time_scale(s) {
            return Some((format!("timeScale({rate})"), 0));
        }
        if let Some(g) = gravity(s) {
            return Some((format!("w.gravity={g}"), if g == 1. { 1 } else { 3 }));
        }
        if let Some(torn) = hem_request(s) {
            return Some((format!("hem({torn})"), 0));
        }
        if let Some(rule) = glass_request(s) {
            return Some((rule.into(), 0));
        }
        if let Some(rule) = film_request(s) {
            return Some((rule.into(), 0));
        }
        let trip = match s {
            "go outside" | "take me outside" | "put me outside" | "let me go outside" => {
                Some("outside")
            }
            "take me to the street" | "put me on the street" | "take me into town" => {
                Some("street")
            }
            "take me to the bridge" | "put me on the bridge" | "take me onto the bridge" => {
                Some("bridge")
            }
            "walk to the fold" | "take me to the fold" | "show me the fold" => Some("hinge"),
            "take me to the forest" | "put me in the forest" | "take me into the woods" => {
                Some("forest")
            }
            "let me walk on water" | "walk on water" | "put me on the water" => Some("water"),
            "bring me back inside" | "take me back inside" | "return inside" | "go back inside" => {
                Some("inside")
            }
            _ => None,
        };
        if let Some(target) = trip {
            return Some((format!("roam('{target}')"), 0));
        }
        if self.set.depth == Depth::Platform {
            // “One minute and thirty seconds” is one operation. Let compound
            // requests reach the Architect intact.
            // A vehicle on the road is independent of the station timetable.
            let simple = !s
                .split(|c: char| !c.is_alphabetic())
                .any(|w| matches!(w, "street" | "road" | "bridge" | "after" | "once"))
                && s.split(" and ").skip(1).all(Departure::time_tail);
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
        // Without water in the air, `it` is something else that should fall.
        if let Some(wish) = crate::liquid::Wish::spoken(s)
            && (wish.is_some() || self.mood.water.is_some())
        {
            return Some((crate::liquid::Wish::rule(&wish), 3));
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
            "rain" | "make it rain" | "let it rain" => ("shower('rain')", 2),
            "storm" | "make a storm" | "thunderstorm" | "make it storm" | "lightning" => {
                ("storm()", 2)
            }
            "fog" | "make it foggy" | "bring in the fog" | "mist" => {
                ("sky({haze:3.2,clouds:0.85})", 2)
            }
            "make the room smokey"
            | "make the room smoky"
            | "make this room smokey"
            | "make this room smoky"
            | "make it smokey"
            | "make it smoky"
            | "fill the room with smoke"
            | "fill this room with smoke"
            | "smoke in the room"
            | "smokey room"
            | "smoky room"
            | "make the room foggy"
            | "make this room foggy"
            | "fill the room with fog"
            | "fill the room with mist"
            | "foggy room"
            | "make the room hazy"
            | "hazy room"
            | "heavy smoke"
            | "thick smoke"
            | "add smoke"
            | "more smoke"
            | "smoke"
            | "smokey"
            | "smoky" => ("sky({haze:3.5})", 1),
            "light smoke" | "a little smoke" | "slightly smokey" | "slightly smoky" => {
                ("sky({haze:2.3})", 1)
            }
            "clear the smoke" | "clear smoke" | "remove the smoke" | "no smoke"
            | "stop the smoke" | "clear the fog" | "clear fog" | "clear the haze"
            | "clear haze" | "clear the air" => ("sky({haze:1})", 0),
            "stop rain" | "stop raining" | "stop the rain" | "clear weather"
            | "clear the weather" => ("clearWeather()", 1),
            "make it snow" | "snow" | "snow outside" | "let it snow" => ("w.snow=1", 2),
            "stop snow" | "stop snowing" | "stop the snow" => ("w.snow=0", 1),
            "clear props" | "clear all props" => ("clearProps()", 1),
            "undo removal" | "undo the removal" => ("undoRemoval()", 1),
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
        if !self.alive(i) || self.people[i].frozen() || self.r.outcome != 0 {
            return false;
        }
        if action == "inspect" {
            return invited && !self.defends(i) && self.investigate(i, target);
        }
        if self.defends(i) {
            let stage = self.mind.cast[i].stage;
            match action {
                "check_secret" if stage == RevealStage::Rattled && target == "here" => {
                    if self.dialogue.check.is_none() {
                        self.begin_secret_check();
                    }
                    return self.dialogue.check.is_some();
                }
                "slip" => {
                    return stage == RevealStage::Slip
                        && invited
                        && self.can_talk(i)
                        && target == "player";
                }
                "concede" | "confide" => {
                    return stage == RevealStage::Cracked
                        && invited
                        && self.can_talk(i)
                        && target.eq_ignore_ascii_case("player");
                }
                _ => {}
            }
        }
        if action == "confide" {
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
            .filter(|&j| self.alive(j));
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
                        && !self.people[j].frozen()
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
                if invited {
                    self.release(j);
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

#[cfg(test)]
mod routes_tests;
