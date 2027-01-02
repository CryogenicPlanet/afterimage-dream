//! A personal dream is a whole simulation. Only the active Game carries
//! the stack. Each sleeper has one world per run, even on another route.
use crate::{
    data::{NAMES, xz},
    dream_layout::{self, DreamLayout},
    environment::Environment,
    game::{Game, Mode},
    geometry::{Batch, Paint},
    journey::{SCRIPT, Set, slot},
    mastery::{Loadout, Returns},
};
use anyhow::{Result, ensure};
use dream_layers::{Depth, Fixture, Place, Resident, Room, SceneStyle};
use glam::{Vec2, Vec3, vec3};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{LazyLock, OnceLock},
};

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Clues {
    first: String,
    second: String,
    third: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hall {
    Tracks,
    Gallery,
    Chapel,
    Recital,
    Orchard,
    Board,
    Meridian,
    MotorCourt,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Recipe {
    host: String,
    title: String,
    hall: Hall,
    cast: [String; 4],
    keepsake: String,
    hint: String,
    identity: String,
    mark: Option<[f32; 2]>,
    stops: Option<[[f32; 2]; 4]>,
    props: Vec<Fixture>,
    environment: Environment,
    accent: u32,
    #[serde(default)]
    snow: f32,
}
pub struct World {
    pub layout: Option<DreamLayout>,
    pub owner: usize,
    pub room: Room,
    pub hall: Hall,
    pub hint: String,
    pub accent: u32,
    pub environment: Environment,
    pub snow: f32,
}
pub(crate) const WATCHERS: [&str; 2] = ["west gallery", "east gallery"];
const PERSONAL_SECONDS: i32 = 270;
const STOPS: [&str; 4] = ["salon", "west aisle", "east aisle", "foyer"];

static RECIPES: LazyLock<Vec<Recipe>> = LazyLock::new(|| {
    let mut recipes: Vec<Recipe> =
        serde_json::from_str(include_str!("memories.json")).expect("personal worlds");
    recipes.sort_by_key(|r| slot(&r.host));
    assert!(recipes.iter().map(|r| r.host.as_str()).eq(NAMES));
    recipes
});

#[cfg(test)]
pub static WORLDS: LazyLock<Vec<&'static World>> = LazyLock::new(|| {
    (0..NAMES.len())
        .map(|i| World::for_run(0, i, VaultState::Hidden))
        .collect()
});

#[derive(Clone, Copy)]
enum VaultState {
    Hidden,
    Found,
    Open,
}

impl World {
    // Set::room, cast roles and interaction labels are borrowed for 'static.
    // Intern only plans actually visited. The mutable simulation, edits and
    // discovery flags remain local to the Game suspended on the dive stack.
    fn for_run(seed: u32, owner: usize, state: VaultState) -> &'static Self {
        type Phases = [OnceLock<Box<World>>; 3];
        static PLANS: LazyLock<Vec<Vec<Phases>>> = LazyLock::new(|| {
            RECIPES
                .iter()
                .map(|r| {
                    let count = if r.mark.is_some() {
                        1
                    } else {
                        dream_layout::VARIANTS
                    };
                    (0..count).map(|_| Phases::default()).collect()
                })
                .collect()
        });
        let recipe = &RECIPES[owner];
        let plans = &PLANS[owner];
        let variant = dream_layout::variant(seed) % plans.len();
        plans[variant][state as usize]
            .get_or_init(|| Box::new(Self::build(recipe.clone(), seed, state)))
    }

    fn build(recipe: Recipe, seed: u32, state: VaultState) -> Self {
        let owner = slot(&recipe.host);
        recipe.environment.validate().expect("personal environment");
        let template = match recipe.hall {
            Hall::Tracks => Some(&SCRIPT.platform),
            Hall::Gallery => Some(&SCRIPT.archive),
            _ => None,
        };
        let layout = template
            .is_none()
            .then(|| DreamLayout::generate(seed, recipe.hall, owner));
        let bounds = template.map_or(dream_layout::BOUNDS, |r| r.bounds);
        let mut places = BTreeMap::new();
        let mut add = |id: &str, at, label: &str, note: &str| {
            places.insert(
                id.to_owned(),
                Place {
                    at,
                    label: label.into(),
                    note: note.into(),
                },
            );
        };
        let mark = if let Some(plan) = &layout {
            for (id, &at) in STOPS.into_iter().chain(WATCHERS).zip(&plan.stops) {
                add(id, at, "", "");
            }
            for lead in &plan.leads {
                add(lead.id, lead.at.into(), lead.label, &lead.note);
            }
            if let Some(panel) = plan.wall_panel_pos
                && !matches!(state, VaultState::Open)
            {
                add(
                    "seam",
                    (panel + Vec2::Y * 0.2).into(),
                    "Press the loose brass seam",
                    "",
                );
            }
            plan.vault_pos.to_array()
        } else {
            for (id, at) in STOPS
                .into_iter()
                .zip(recipe.stops.expect("specialized hall stops"))
            {
                add(id, at, "", "");
            }
            for (id, at) in WATCHERS.into_iter().zip([
                [bounds[0] + 1.54, bounds[1] + 3.47],
                [bounds[2] - 1.42, bounds[3] - 3.12],
            ]) {
                add(id, at, "", "");
            }
            recipe.mark.expect("specialized hall vault")
        };
        add("memory", mark, &format!("Read the {}", recipe.keepsake), "");
        let cast = recipe
            .cast
            .into_iter()
            .enumerate()
            .map(|(i, who)| {
                let index = slot(&who);
                let host = index == owner;
                let role = if host { "Dreamer" } else { "Visitor" }.into();
                let identity = if host {
                    format!("{} {}", recipe.identity, recipe.hint)
                } else {
                    format!("You remember {} telling you “{}”", recipe.host, recipe.hint)
                };
                Resident {
                    who,
                    role,
                    identity,
                    stops: vec![STOPS[i].into(), STOPS[(i + 1) % 4].into()],
                    dwell: 7. + 1.6 * i as f32,
                }
            })
            .collect();
        let mut props = template.map(|t| t.props.clone()).unwrap_or_default();
        props.extend(recipe.props);
        let room = Room {
            title: recipe.title,
            host: recipe.host,
            style: template.map_or(SceneStyle::Pavilion, |r| r.style),
            seconds: PERSONAL_SECONDS as u32,
            objective: match state {
                VaultState::Hidden => {
                    format!("Search {}’s dream for the hidden vault", NAMES[owner])
                }
                VaultState::Found
                    if layout.as_ref().is_some_and(|l| l.wall_panel_pos.is_some()) =>
                {
                    "Open the false panel at the brass seam".into()
                }
                VaultState::Found => "Reach the vault and crack the safe with Tab".into(),
                VaultState::Open => format!("Recover the {}", recipe.keepsake),
            },
            after: String::new(),
            leave: "Bring the memory back".into(),
            introduction: recipe.hint.clone(),
            missing_front: String::new(),
            missing_back: String::new(),
            entry: template.map_or(dream_layout::ENTRY, |r| r.entry),
            bounds,
            places,
            cast,
            props,
        };
        room.validate()
            .expect("personal dream has a host and reachable stops");
        Self {
            layout,
            owner,
            room,
            hall: recipe.hall,
            hint: recipe.hint,
            environment: recipe.environment,
            accent: recipe.accent,
            snow: recipe.snow,
        }
    }
    fn finding(&self, dream: &crate::data::Dream, depth: usize) -> String {
        let clues = &dream.mission().memories.as_ref().expect("layered mission")[&self.room.host];
        let clue = match depth {
            1 => &clues.first,
            2 => &clues.second,
            3 => &clues.third,
            _ => unreachable!("invalid personal layer"),
        };
        // The four suspects occupy cast slots 2..6. Each of the three
        // possible two-pair partitions appears in at least two dreams.
        // XOR with a nonzero two-bit mask picks the partner, so the
        // ordering never identifies the answer and different pairs agree.
        let answer = dream.answer;
        let other = 2 + ((answer - 2) ^ (1 + self.owner % 3));
        let pair = format!(
            "{} and {}",
            NAMES[answer.min(other)],
            NAMES[answer.max(other)]
        );
        format!(
            "{}  /  {}",
            self.room.host,
            dream.fill(clue).replace("{pair}", &pair)
        )
    }

    fn stage(&'static self) -> Set {
        let mut set = Set::new(Depth::Memory);
        set.memory = Some(self);
        set.present = std::array::from_fn(|i| {
            if let Some(name) = NAMES.get(i) {
                self.room.resident(name).is_some()
            } else {
                i < NAMES.len() + WATCHERS.len()
            }
        });
        set
    }

    pub fn vault_approach(&self) -> Vec2 {
        self.layout
            .as_ref()
            .map_or_else(|| self.mark() + Vec2::Y * 1.35, |l| l.vault_approach)
    }

    pub fn panel(&self) -> Option<Vec2> {
        self.layout.as_ref()?.wall_panel_pos
    }

    pub fn place_floor(&self, id: &str) -> f32 {
        let Some(plan) = &self.layout else { return 0. };
        match id {
            "memory" | "seam" => plan.vault_floor,
            _ => STOPS
                .into_iter()
                .chain(WATCHERS)
                .position(|name| name == id)
                .map(|i| plan.stop_floors[i])
                .or_else(|| {
                    plan.leads
                        .iter()
                        .find(|lead| lead.id == id)
                        .map(|lead| lead.floor)
                })
                .unwrap_or(0.),
        }
    }

    pub fn mark_3d(&self) -> Vec3 {
        xz(self.mark(), self.place_floor("memory"))
    }

    pub fn mark(&self) -> Vec2 {
        Vec2::from_array(self.room.places["memory"].at)
    }
}

#[derive(Default)]
pub struct Dives {
    /// Loaded at the start of a round. A win only benefits the next one.
    pub loadout: Loadout,
    /// We only certify a clue after a voluntary return all the way to
    /// the hotel. A kick clears the current descent, never previous trips.
    returning: Returns,
    secured: Returns,
    /// A suspended parent is always present for a guest scene. Slots are
    /// indexed by owner, not depth, so backtracking never aliases two minds.
    path: Vec<usize>,
    asleep: BTreeMap<usize, Box<Game>>,
    pub epoch: u64,
    pub reward: Option<String>,
    credited: bool,
    /// The player remembers keepsakes across thresholds. Conversations and
    /// incidental room notes live in that world's own journal.
    findings: Vec<String>,
    // A lead can catch the light before it is read. Never count a glance as evidence.
    spotted: BTreeSet<(usize, &'static str)>,
}
fn personal_seconds(tier: crate::mastery::Sedative) -> i32 {
    PERSONAL_SECONDS + tier.seconds() - crate::mastery::Sedative::Light.seconds()
}

const ROOT: usize = NAMES.len();
impl Dives {
    pub fn depth(&self) -> usize {
        self.path.len()
    }
    pub fn limit(&self) -> usize {
        self.loadout.selected().layers()
    }
    pub fn seconds(&self) -> i32 {
        personal_seconds(self.loadout.selected())
    }
    pub fn at_limit(&self) -> &'static str {
        if self.loadout.selected() < self.loadout.unlocked() {
            "Choose a stronger sedative before your next mission."
        } else if self.limit() < 3 {
            "Bring clues back to the hotel and solve missions to train."
        } else {
            "You’ve reached the deepest layer."
        }
    }
    // The notebook follows the player in both directions. Each room keeps
    // its other events and dialogue to itself, including on a branch revisit.
    fn sync_findings(&self, notes: &mut Vec<String>) -> usize {
        let before = notes.len();
        for clue in &self.findings {
            if !notes.contains(clue) {
                notes.push(clue.clone());
            }
        }
        notes.len() - before
    }

    pub fn path_label(&self) -> String {
        std::iter::once("Hotel")
            .chain(self.path.iter().map(|&i| NAMES[i]))
            .collect::<Vec<_>>()
            .join("  /  ")
    }
    pub fn parent(&self) -> &'static str {
        self.path
            .iter()
            .rev()
            .nth(1)
            .map_or("the hotel", |&i| NAMES[i])
    }
}

impl Game {
    pub fn complete_story(&mut self, career: &mut crate::mastery::Career) {
        if self.r.outcome != 1 || self.set.memory.is_some() || self.dives.credited {
            return;
        }
        self.dives.credited = true;
        let before = career.unlocked();
        career.complete(self.title(), &self.dives.secured);
        let now = career.unlocked();
        self.dives.reward = career.warning.clone().or_else(|| {
            if now > before {
                Some(format!(
                    "{} unlocked   ·   {} guest layers   ·   {}s each   ·   Equip with C",
                    now.name(),
                    now.layers(),
                    personal_seconds(now)
                ))
            } else {
                career
                    .progress()
                    .map(|progress| format!("Next   ·   {progress}"))
            }
        });
    }
    /// Hotel is the base. The planting contract requires two further
    /// thresholds, so never start it on a loadout that strands the player.
    pub fn ready_to_start(&self) -> bool {
        self.frame.is_none() || self.dives.limit() >= 2
    }
    pub fn cycle_sedative(&mut self) {
        if !self.started && (self.can_dive() || self.frame.is_some()) {
            self.dives.loadout.cycle();
        }
    }
    pub fn can_dive(&self) -> bool {
        self.frame.is_none() && self.dream.mission().memories.is_some()
    }

    pub fn scene_id(&self) -> i32 {
        self.set.memory.map_or(self.set.depth as i32, |w| {
            Depth::Memory as i32 + w.owner as i32
        })
    }
    pub fn can_enter_memory(&self, who: usize) -> Result<()> {
        ensure!(
            self.can_dive() && who < NAMES.len(),
            "Choose a named dreamer."
        );
        ensure!(
            !self.dives.path.contains(&who),
            "You’re already inside {}’s dream.",
            NAMES[who]
        );
        ensure!(
            self.dives.depth() < self.dives.limit(),
            "R wakes you one layer. {}",
            self.dives.at_limit()
        );
        ensure!(
            !self
                .dives
                .asleep
                .get(&who)
                .is_some_and(|g| g.r.outcome != 0),
            "{}’s dream has ended.",
            NAMES[who]
        );
        ensure!(
            self.started && self.mode == Mode::Play && self.r.outcome == 0 && !self.hunted(),
            "Lose the crowd first."
        );
        ensure!(self.can_talk(who), "Move closer to {}.", NAMES[who]);
        Ok(())
    }
    pub fn enter_memory(&mut self) -> Result<()> {
        let who = self.talk_target().map_err(anyhow::Error::msg)?;
        self.can_enter_memory(who)?;
        let world = World::for_run(self.dream.seed, who, VaultState::Hidden);
        let mut incoming = if let Some(g) = self.dives.asleep.remove(&who) {
            g
        } else {
            let set = world.stage();
            // Independent physics arena. Siblings can be at exactly the same
            // coordinates and still retain their original velocities and handles.
            let mut g = Box::new(Self::load_scene(self.dream.seed, set, None)?);
            g.sandbox = self.sandbox;
            g.r.deadline = self.dives.seconds() * 30;
            g
        };
        self.record("Threshold", &format!("Entering {}’s dream", NAMES[who]));
        let mut dives = std::mem::take(&mut self.dives);
        let parent = dives.path.last().copied().unwrap_or(ROOT);
        dives.path.push(who);
        self.transfer(&mut incoming, false);
        dives.sync_findings(&mut self.notes);
        dives.asleep.insert(parent, incoming);
        dives.epoch += 1;
        self.dives = dives;
        let line = format!(
            "{}’s dream   /   {}\n{}",
            NAMES[who], world.room.title, world.hint
        );
        self.record("Arrival", &line);
        self.say(line, 6.);
        Ok(())
    }

    pub fn leave_memory(&mut self, kicked: bool) -> Result<()> {
        ensure!(
            self.set.memory.is_some() && !self.dives.path.is_empty(),
            "You’re already at the hotel."
        );
        let parent = self.dives.path.iter().rev().nth(1).copied().unwrap_or(ROOT);
        let mut incoming = self
            .dives
            .asleep
            .remove(&parent)
            .ok_or_else(|| anyhow::anyhow!("Missing parent dream"))?;
        let outcome = self.r.outcome;
        let collected = self.remembered();
        let mut dives = std::mem::take(&mut self.dives);
        let who = dives.path.pop().unwrap();
        let host = NAMES[who];
        if kicked {
            dives.returning = Returns::default();
        } else {
            if collected {
                dives.returning.bring_back(host, dives.depth() + 1);
            }
            if dives.path.is_empty() {
                dives.secured.merge(&std::mem::take(&mut dives.returning));
            }
        }
        let threshold_note = if kicked && outcome == 3 {
            format!("{host}’s dream timed out")
        } else if kicked && outcome == 2 {
            format!("Caught in {host}’s dream")
        } else if kicked {
            format!("{host}’s dream collapsed")
        } else {
            format!("Waking from {host}’s dream")
        };
        self.record("Threshold", &threshold_note);
        self.transfer(&mut incoming, true);
        // Only the observations made by the player travel back. A resident’s
        // dialogue, attention, equipment and pending changes stay in their world.
        let count = dives.sync_findings(&mut self.notes);
        dives.asleep.insert(who, incoming);
        dives.epoch += 1;
        self.dives = dives;
        let destination = self
            .set
            .memory
            .map_or("the hotel", |w| w.room.title.as_str());
        let note = if count > 0 {
            "   ·   New evidence in Notes"
        } else {
            ""
        };
        let (headline, detail_tail, alarm) = if kicked && outcome == 3 {
            let tail = if collected {
                "   ·   Wake with R before 00:00 to keep dive credit"
            } else {
                "   ·   Dream clock reached 00:00"
            };
            (
                format!("{host}’s dream ran out of time"),
                tail,
                Some(format!("{host}’s dream timed out")),
            )
        } else if kicked && outcome == 2 {
            let tail = if collected {
                "   ·   Caught before waking cleanly"
            } else {
                "   ·   Caught by pursuers"
            };
            (
                format!("{host}’s subconscious forced you awake"),
                tail,
                Some(format!("Caught in {host}’s dream")),
            )
        } else if kicked {
            (
                format!("{host}’s dream collapsed"),
                "",
                Some(format!("{host}’s dream collapsed")),
            )
        } else {
            (format!("Woke from {host}’s dream"), "", None)
        };
        let line = format!("{headline}\nBack in {destination}{note}{detail_tail}");
        self.record("Arrival", &line);
        self.say(line, if kicked { 7.5 } else { 5. });
        if let Some(reason) = alarm {
            self.alarm = Some((self.ui_time() + 7.5, reason));
        }
        Ok(())
    }

    pub fn kick_if_needed(&mut self) {
        if self.r.outcome != 0 && self.set.memory.is_some() {
            self.leave_memory(true)
                .expect("active memory has a suspended parent");
        }
    }

    fn memory_key(&self) -> &'static str {
        match self.dives.depth() {
            1 => "memory/1",
            2 => "memory/2",
            3 => "memory/3",
            _ => unreachable!("only active personal worlds have keepsakes"),
        }
    }
    pub fn remembered(&self) -> bool {
        self.set.memory.is_some() && self.opened.contains(self.memory_key())
    }
    /// Read the live or suspended vault for the Kick cue and its notebook
    /// entry. Suspended rooms have no active depth, so never call remembered
    /// on their empty dive stacks.
    pub(crate) fn vault_status(&self, owner: usize) -> Option<&'static str> {
        let active = self.set.memory.is_some_and(|w| w.owner == owner);
        let room = if active {
            self
        } else {
            self.dives.asleep.get(&owner)?
        };
        Some(if active && self.remembered() {
            "Memory taken"
        } else if !active && room.opened.iter().any(|key| key.starts_with("memory/")) {
            if room.r.outcome != 0 {
                "Kicked out"
            } else if self.dives.path.contains(&owner) {
                "Memory taken"
            } else {
                "Extracted"
            }
        } else if room.safe_opened {
            "Open"
        } else if room.safe_discovered {
            "Uncovered"
        } else {
            "Entered"
        })
    }

    pub fn vault_approach(&self) -> Option<Vec2> {
        self.set.memory.map(World::vault_approach)
    }

    pub fn vault_approach_3d(&self) -> Option<Vec3> {
        Some(xz(self.vault_approach()?, self.safe_floor()))
    }

    pub fn reveal_vault(&mut self, reason: &str) {
        let Some(world) = self.set.memory else { return };
        if self.safe_discovered && !self.safe_opened {
            return;
        }
        let state = if self.safe_opened {
            VaultState::Open
        } else {
            VaultState::Found
        };
        self.set.memory = Some(World::for_run(self.dream.seed, world.owner, state));
        if !self.safe_discovered {
            self.safe_discovered = true;
            if !self.safe_opened {
                self.glint(world.mark_3d() + Vec3::Y * 1.36);
            }
            self.record("Vault", reason);
            self.say(reason, 4.);
        }
    }

    pub(crate) fn sees_vault(&self, world: &World, range: f32) -> bool {
        let p = world.mark();
        let eye = xz(self.camera.p, self.camera.eye);
        let safe = world.mark_3d() + Vec3::Y * 1.36;
        (self.feet - world.place_floor("memory")).abs() < 2.2
            && self.camera.p.distance_squared(p) <= range * range
            && self.nav.line(eye, safe)
            && self.world.clear_ray(eye, safe)
            && self.fleet.clear_ray(eye, safe, None)
    }

    pub(crate) fn vault_passage_open(&self, world: &World) -> bool {
        world.panel().is_some_and(|p| {
            // A peephole or a blast on an unrelated wall isn't a passage.
            self.vault_approach().is_some_and(|approach| {
                self.nav
                    .walk_level(approach, p - Vec2::Y * 0.65, world.place_floor("seam"))
            })
        })
    }

    pub(crate) fn seam_in_view(&self) -> bool {
        let Some(world) = self.set.memory else {
            return false;
        };
        let Some(panel) = world.panel() else {
            return false;
        };
        let floor = world.place_floor("seam");
        let delta = panel - self.camera.p;
        if self.safe_opened
            || self.mode != Mode::Play
            || self.excursion.is_some()
            || (self.feet - floor).abs() > 0.75
            || delta.length_squared() > 3.2_f32.powi(2)
            || delta
                .normalize_or_zero()
                .dot(-crate::data::heading(self.camera.yaw))
                < 0.8
            || self.camera.pitch.abs() > 0.86
            || self.vault_passage_open(world)
        {
            return false;
        }
        let eye = xz(self.camera.p, self.camera.eye);
        let edge = xz(panel + Vec2::Y * 0.2, floor + 1.32);
        self.nav.line(eye, edge)
            && self.world.clear_ray(eye, edge)
            && self.fleet.clear_ray(eye, edge, None)
    }

    fn glint(&mut self, at: Vec3) {
        self.story_sound(crate::sound::SoundKind::Bell, at, 7., 0.28, 1.45);
    }

    pub(crate) fn spot_vault(&mut self) {
        let Some(world) = self.set.memory else { return };
        if self.mode != Mode::Play || self.excursion.is_some() {
            return;
        }
        if !self.safe_discovered
            && self.sees_vault(world, 4.2)
            && (world.mark() - self.camera.p)
                .normalize_or_zero()
                .dot(-crate::data::heading(self.camera.yaw))
                > 0.62
        {
            self.reveal_vault("A brass dial catches the light. The safe is still locked.");
            return;
        }
        let Some(plan) = &world.layout else { return };
        if !self.dives.spotted.contains(&(world.owner, "seam")) && self.seam_in_view() {
            self.dives.spotted.insert((world.owner, "seam"));
            self.glint(xz(world.panel().unwrap(), self.safe_floor() + 1.2));
        } else if plan.leads.iter().any(|l| {
            l.at.distance_squared(self.camera.p) < 2.65 * 2.65
                && !self.opened.contains(l.id)
                && !self.dives.spotted.contains(&(world.owner, l.id))
        }) && let Some((id, _)) = self.fixture()
            && let Some(lead) = plan.leads.iter().find(|l| l.id == id)
            && !self.opened.contains(id)
            && self.dives.spotted.insert((world.owner, id))
        {
            self.glint(xz(lead.at, lead.floor + 1.2));
            self.say("A lead to the hidden vault.", 2.);
        }
    }

    pub fn read_memory(&mut self, world: &World) {
        // All personal room fixtures share journey's E interaction. Dispatch
        // scenery first, even on a revisit with an already opened safe.
        let Some((id, _)) = self.fixture() else {
            return;
        };
        if id == "seam" {
            if let Some(p) = world.panel() {
                let cut = format!(
                    "fracture({{x:{},y:{},z:{}}},1.66)",
                    p.x,
                    world.place_floor("seam") + 1.12,
                    p.y
                );
                if let Err(err) = self.rule(&cut, 2) {
                    self.say(err.to_string(), 3.);
                }
            }
            return;
        }
        if id != "memory" {
            let lead = &world.room.places[id];
            if self.opened.insert(id.into()) {
                self.notes.push(lead.note.clone());
                self.record("Lead", &lead.note);
            }
            self.say(&lead.note, 6.);
            return;
        }
        if self.has_sealed_safe() {
            self.reveal_vault("The hidden vault.");
            let line = format!(
                "Sealed inside {}’s subconscious safe. Press Tab to shape the dream and crack it open (blast, melt, lower gravity, or craft a breacher).",
                world.room.host
            );
            self.say(line, 6.);
            return;
        }
        let line = world.finding(&self.dream, self.dives.depth());
        if self.remembered() {
            self.say(line, 6.);
        } else {
            self.dives.findings.push(line.clone());
            self.evidence(self.memory_key(), line);
        }
    }
    pub fn memory_view(&self, world: &World, b: &mut Batch) {
        let t = self.time();
        let foot = world.mark_3d();
        let q = foot + Vec3::Y * (1.36 + 0.031 * (t * 2.2).sin());
        let sealed = self.has_sealed_safe();
        let gain = if self.remembered() { 0.21 } else { 1. };
        let rim = Paint::new(0xffcb7b, 0.18, 0.72, 0.55 * gain, 4.);
        let enamel = Paint::new(world.accent, 0.21, 0.45, 0.22 * gain, 4.);
        let draw = match world.hall {
            Hall::Tracks | Hall::Gallery | Hall::Meridian | Hall::MotorCourt => mechanical::draw,
            Hall::Chapel | Hall::Recital | Hall::Orchard | Hall::Board => jewel::draw,
        };
        if !sealed {
            draw(world.hall, b, q, t, enamel, rim);
        }
        // Classic Inception subconscious safe encasing the memory on its stand:
        // dark forged steel vault with brass trim, combination wheel and bolts.
        let steel = Paint::new(0x1c212b, 0.36, 0.86, 0., 0.);
        let iron = Paint::new(0x2a303d, 0.30, 0.82, 0., 0.);
        let brass = Paint::new(0xdca859, 0.22, 0.88, 0.08, 0.);
        let seam = Paint::new(world.accent, 0.2, 0.2, if sealed { 2.4 } else { 0.4 }, 4.);
        let center = foot + Vec3::Y * 1.34;
        // Back, left, right, top and bottom vault walls (open front faces +Z).
        b.block(center + vec3(0., 0., -0.27), vec3(0.58, 0.74, 0.055), steel);
        b.block(center + vec3(-0.27, 0., 0.), vec3(0.055, 0.74, 0.58), steel);
        b.block(center + vec3(0.27, 0., 0.), vec3(0.055, 0.74, 0.58), steel);
        b.block(center + vec3(0., 0.355, 0.), vec3(0.60, 0.055, 0.60), iron);
        b.block(center + vec3(0., -0.355, 0.), vec3(0.60, 0.05, 0.60), iron);
        // Brass corner framing strips around the front rim.
        for sx in [-0.285_f32, 0.285] {
            b.block(
                center + vec3(sx, 0., 0.285),
                vec3(0.032, 0.74, 0.032),
                brass,
            );
        }
        for sy in [-0.365_f32, 0.365] {
            b.block(
                center + vec3(0., sy, 0.285),
                vec3(0.60, 0.032, 0.032),
                brass,
            );
        }
        // Vault door hinged on the left (-X, +Z) edge: sealed shut or swung 115° open.
        let hinge = center + vec3(-0.26, 0., 0.275);
        let door_angle = if sealed { 0. } else { -2.02 };
        let door_rot = glam::Quat::from_rotation_y(door_angle);
        let door_m = glam::Mat4::from_rotation_translation(door_rot, hinge);
        let door_box = |b: &mut Batch, local: Vec3, scale: Vec3, paint: Paint| {
            b.put(
                crate::geometry::Shape::Block,
                door_m * crate::geometry::transform(local, scale, glam::Quat::IDENTITY),
                paint,
            );
        };
        door_box(b, vec3(0.26, 0., 0.), vec3(0.52, 0.68, 0.048), iron);
        // Brass locking bolts on the latch edge.
        for sy in [-0.19_f32, 0.19] {
            door_box(b, vec3(0.51, sy, 0.), vec3(0.06, 0.036, 0.032), brass);
        }
        // Combination dial and 4-spoke brass wheel on the front of the vault door.
        door_box(b, vec3(0.26, 0., 0.042), vec3(0.14, 0.14, 0.028), brass);
        door_box(b, vec3(0.26, 0., 0.064), vec3(0.22, 0.024, 0.018), brass);
        door_box(b, vec3(0.26, 0., 0.064), vec3(0.024, 0.22, 0.018), brass);
        if sealed {
            // Luminous amber/accent glow seeping around the locked door seams.
            b.block(
                center + vec3(0.245, 0., 0.285),
                vec3(0.012, 0.64, 0.012),
                seam,
            );
            b.block(
                center + vec3(0., 0.335, 0.285),
                vec3(0.50, 0.012, 0.012),
                seam,
            );
        }
        // Tiny travelling highlights lead the eye to an unread memory.
        if !self.remembered() {
            for i in 0..16 {
                let a = i as f32;
                let phase = (a * 0.618034 + t * 0.32).fract();
                let (s, c) = (a * 2.4 + t * 0.79).sin_cos();
                let radius = if sealed { 0.38 } else { 0.24 } + 0.041 * (3.8 * a + t).sin();
                let r = 0.008 * (phase * std::f32::consts::PI).sin().max(0.035);
                b.oval(
                    q + vec3(s * radius, (phase - 0.5) * 0.57, c * radius),
                    Vec3::splat(r),
                    Paint::new(world.accent, 0.3, 0.25, 3.1, 4.),
                );
            }
        }
        // The inlay goes dark when this dream has yielded its clue.
        b.disc(
            foot + Vec3::Y * 0.955,
            0.164,
            0.006,
            Paint::new(world.accent, 0.25, 0.16, 0.52 * gain, 4.),
        );
    }
}

mod jewel;
mod mechanical;
#[cfg(test)]
mod tests;
