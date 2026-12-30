//! The Architect prepares a rule, but only the simulation may release it.
//! An order belongs to one layer. Pausing or visiting a deeper dream freezes it.
mod rehearse;

use crate::{
    construction::{Stage, Ticket, Work},
    data::{BOOK, Change, Direction, Mood},
    flight::Trigger,
    game::{Channel, Game},
    persona::Aim,
};
use anyhow::{Context, Result, bail, ensure};
use dream_layers::{Departure, Depth};
use serde::Deserialize;

#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum When {
    Assemble(String),
    Start(String),
    Finish(String),
    Seconds(u32),
    Lap(i32),
    Room(u16),
    Cross(u32),
    Arrival(String),
    Align(crate::transit::sight::Alignment),
    Fold,
    #[serde(skip)]
    Next,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub when: When,
    pub code: String,
    pub caption: Option<String>,
}

#[derive(Clone)]
struct Rule {
    origin: Option<&'static crate::studies::Study>,
    code: String,
    weight: usize,
    model: bool,
    // A delayed launch belongs to the click that queued it, even across tool changes.
    trigger: Option<Trigger>,
}

#[derive(Clone)]
pub(crate) struct Job {
    id: u32,
    action: String,
    original: Option<(std::time::Instant, String)>,
    aim: Option<Aim>,
    when: When,
    due: Option<u32>,
    rule: Option<Rule>,
    waiting_for_floor: bool,
    start_crossings: u32,
    aligned_since: Option<u32>,
}

const CAPACITY: usize = 8;

impl Job {
    fn authored(&self) -> bool {
        self.rule.as_ref().is_some_and(|r| r.origin.is_some())
    }

    fn detached(&self, world: &crate::environment::Environment) -> bool {
        // Independent triggers may fire together. An authored reward,
        // however, belongs to the original installation even on the tick
        // that latched it. Never grant evidence on a replacement.
        match &self.when {
            When::Room(_) => self.authored() && world.lift.is_none(),
            When::Align(a) => {
                (self.due.is_none() || self.authored()) && a.validate(&world.motion).is_err()
            }
            _ => false,
        }
    }

    fn unhooked(
        &self,
        before: &crate::environment::Environment,
        after: &crate::environment::Environment,
    ) -> bool {
        self.detached(after)
            || match &self.when {
                When::Room(_) => {
                    self.authored() && before.lift.map(|l| l.seed) != after.lift.map(|l| l.seed)
                }
                When::Align(a) => {
                    (self.due.is_none() || self.authored())
                        && crate::transit::replaced(&a.name, &before.motion, &after.motion)
                }
                _ => false,
            }
    }

    fn timing(&self, now: u32) -> String {
        let title = |id: &str| {
            let name = BOOK.events[id].title.to_lowercase();
            if name.starts_with("the ") {
                name
            } else {
                format!("the {name}")
            }
        };
        match &self.when {
            _ if self.waiting_for_floor => "waiting for the floor".into(),
            When::Next => "up next".into(),
            _ if self.due.is_some_and(|t| t <= now) && self.rule.is_none() => match &self.when {
                When::Assemble(id) => format!("{} prep is underway", BOOK.events[id].title),
                When::Seconds(_) => "timer elapsed".to_owned(),
                _ => "cue reached".to_owned(),
            },
            When::Seconds(_) if self.due.is_some_and(|t| t <= now) => "ready".to_owned(),
            When::Seconds(_) => {
                format!("in {}s", self.due.unwrap().saturating_sub(now).div_ceil(60))
            }
            When::Cross(1) => "next time you pass through a portal".into(),
            When::Cross(n) => format!("after {n} portal crossings"),
            When::Room(n) => format!("in lobby {n}"),
            When::Lap(n) => format!("after lap {n}"),
            When::Arrival(name) => format!("when {name} arrives"),
            When::Align(a) => format!("when {} lines up", a.name),
            When::Fold => "when the fold settles".into(),
            When::Assemble(id) => format!("{} prep", BOOK.events[id].title.to_lowercase()),
            When::Start(id) => format!("as {} starts", title(id)),
            When::Finish(id) => format!("after {}", title(id)),
        }
    }
    fn label(&self, now: u32) -> String {
        let when = self.timing(now);
        let mut action = self.action.chars().take(46).collect::<String>();
        if action.len() < self.action.len() {
            action.push('…');
        }
        format!("#{}  ·  {}  ·  {action}", self.id, when)
    }
}

// Ticket IDs are unique within a visit. A history step owns only orders
// written with its setup. An unrelated later timer must keep running.
// Missing, explicitly cancelled and consumed tickets are never reconstructed.
#[derive(Default, Clone)]
pub(crate) struct Attached {
    pub live: Vec<u32>,
    dormant: Vec<Job>,
    since: u32,
    crossings: u32,
}
impl Attached {
    pub fn prepare(&mut self, g: &Game, next: &Mood) -> Result<()> {
        self.live.retain(|&id| g.queue.contains(id));
        let before = &g.mood.environment;
        let after = &next.environment;
        for j in &g.queue.jobs {
            if j.unhooked(before, after) && !self.live.contains(&j.id) {
                self.live.push(j.id);
            }
        }
        ensure!(
            g.queue.jobs.len() - self.live.len() + self.dormant.len() <= CAPACITY,
            "This edit restores scheduled changes. Free a place in the queue first."
        );
        for j in &self.dormant {
            ensure!(!j.detached(after), "The puzzle’s anchors have changed.");
            if matches!(j.when, When::Seconds(_)) {
                let remaining = j.due.unwrap().saturating_sub(self.since);
                ensure!(
                    g.step_no.saturating_add(remaining) < (g.r.deadline as u32).saturating_mul(2),
                    "This timer would outlast the dream."
                );
            }
            if matches!(j.when, When::Start(_) | When::Finish(_) | When::Assemble(_))
                && j.due.is_none()
            {
                g.order_due(&j.when, None)?;
            }
        }
        Ok(())
    }

    // Swap only after the geometry and occupancy checks have committed.
    pub fn exchange(&mut self, g: &mut Game) {
        let mut missing = Vec::new();
        g.queue.jobs.retain(|j| {
            if !self.live.contains(&j.id) {
                return true;
            }
            let mut parked = j.clone();
            parked.aligned_since = None;
            if parked.authored() && matches!(parked.when, When::Align(_) | When::Room(_)) {
                parked.due = None;
            }
            missing.push(parked);
            false
        });
        self.live.clear();
        for mut j in self.dormant.drain(..) {
            if let When::Seconds(_) = j.when {
                j.due = Some(g.step_no + j.due.unwrap().saturating_sub(self.since));
            }
            if let When::Cross(_) = j.when {
                j.start_crossings += g.crossings.saturating_sub(self.crossings);
            }
            self.live.push(j.id);
            g.queue.jobs.push(j);
        }
        g.queue.jobs.sort_by_key(|j| j.id);
        self.dormant = missing;
        self.since = g.step_no;
        self.crossings = g.crossings;
    }
}

#[derive(Default)]
pub struct Queue {
    next: u32,
    jobs: Vec<Job>,
}
impl Queue {
    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }
    pub fn wants_floor(&self) -> bool {
        self.jobs.iter().any(|j| j.waiting_for_floor)
    }
    pub fn contains(&self, id: u32) -> bool {
        self.jobs.iter().any(|job| job.id == id)
    }
    pub fn ids(&self) -> Vec<u32> {
        self.jobs.iter().map(|j| j.id).collect()
    }
    pub fn work(&self, now: u32) -> impl Iterator<Item = Work<'_>> {
        self.jobs.iter().map(move |job| {
            let stage = if job.rule.is_some() {
                Stage::Waiting
            } else {
                Stage::Pending
            };
            let mut row = Work::new(stage, &job.action);
            row.hint = job.timing(now);
            row.ticket = Some(Ticket::Order(job.id));
            row
        })
    }
    pub fn sight_hint(&self, camera: crate::stage::Camera) -> Option<String> {
        self.jobs
            .iter()
            .filter_map(|j| {
                let When::Align(a) = &j.when else { return None };
                if j.due.is_some() {
                    return None;
                }
                let (distance, hint) = a.near(camera, j.aligned_since.is_some())?;
                Some((distance, &a.name, hint))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, name, hint)| format!("{name}    ·    {hint}"))
    }

    pub fn labels(&self, now: u32) -> impl Iterator<Item = String> {
        self.jobs.iter().map(move |j| {
            let mut label = j.label(now);
            if j.rule.is_none() && j.due.is_none_or(|t| t > now) {
                label.push_str("  ·  preparing");
            }
            label
        })
    }
    pub fn original(&self, id: u32) -> Option<&str> {
        self.jobs
            .iter()
            .find(|j| j.id == id)?
            .original
            .as_ref()
            .map(|(_, s)| s.as_str())
    }
    pub fn pending_before(&self, submitted: std::time::Instant) -> bool {
        self.jobs
            .iter()
            .find(|j| j.rule.is_none())
            .and_then(|j| j.original.as_ref())
            .is_some_and(|(t, _)| *t <= submitted)
    }
    pub fn unprepared(&self) -> Option<(u32, String, Option<Aim>)> {
        self.jobs
            .iter()
            .find(|j| j.rule.is_none())
            .map(|j| (j.id, j.action.clone(), j.aim.clone()))
    }
    // A signal transitions each waiting order once, including when an
    // interrupted performance resumes or a second instance is called later.
    fn release(&mut self, event: &str, start: bool, now: u32) {
        for job in &mut self.jobs {
            if job.due.is_none()
                && match &job.when {
                    When::Start(id) => start && id == event,
                    When::Finish(id) => !start && id == event,
                    _ => false,
                }
            {
                job.due = Some(now);
            }
        }
    }
}

fn cue(s: &str) -> Option<&'static str> {
    let s = s.strip_prefix("the ").unwrap_or(s);
    BOOK.events.iter().find_map(|(id, e)| {
        let title = e.title.to_lowercase();
        (id == s || title.trim_start_matches("the ") == s || e.aliases.iter().any(|a| a == s))
            .then_some(id.as_str())
    })
}

fn physical_cue(g: &Game, s: &str) -> Option<When> {
    use crate::interaction::count;
    if matches!(
        s,
        "the fold settles" | "the fold finishes" | "the city finishes folding"
    ) {
        return Some(When::Fold);
    }
    // Resolve only an actual mover. A guest or the station train may
    // also arrive, but neither signals completion of an animated route.
    if let Some(subject) = s.strip_suffix(" arrives") {
        let name = subject.strip_prefix("the ").unwrap_or(subject);
        if name == "train" && g.set.depth == Depth::Platform
            || crate::data::NAMES
                .iter()
                .any(|n| n.eq_ignore_ascii_case(name))
        {
            return None;
        }
        let motions = &g.mood.environment.motion;
        let mover = motions
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(subject) || m.name.eq_ignore_ascii_case(name))?;
        return Some(When::Arrival(mover.name.clone()));
    }
    let lap = s
        .strip_prefix("i finish ")
        .or_else(|| s.strip_prefix("i complete "))
        .unwrap_or(s);
    if let Some(n) = lap
        .strip_prefix("lap ")
        .or_else(|| lap.strip_suffix(" laps"))
        .or_else(|| lap.strip_suffix(" lap"))
    {
        let n = match n {
            "a" | "my first" | "the first" => 1,
            "my second" | "the second" => 2,
            "my third" | "the third" => 3,
            _ => count(n)?,
        };
        return Some(When::Lap(n.try_into().ok()?));
    }
    // Crossings count forward from submission. Laps are absolute.
    if !s.contains("portal") {
        return None;
    }
    let words = s.split_whitespace().collect::<Vec<_>>();
    let n = match words.as_slice() {
        ["i", "cross", "a" | "the", "portal", tail @ ..]
        | [
            "i",
            "go" | "walk",
            "through",
            "a" | "the",
            "portal",
            tail @ ..,
        ] => match tail {
            [] | ["once"] => 1,
            ["twice"] => 2,
            [n, "times"] => count(n)?,
            _ => return None,
        },
        ["the", "next", "portal", "crossing"] => 1,
        [n, "portal", "crossing" | "crossings" | "passages"]
        | [n, "more", "portal", "crossings" | "passages"]
        | ["the", "next", n, "portal", "crossings" | "passages"] => count(n)?,
        _ => return None,
    };
    Some(When::Cross(n))
}

fn timing(g: &Game, s: &str) -> Option<When> {
    let s = s.to_ascii_lowercase();
    let (key, name) = s.split_once(' ')?;
    if matches!(key, "when" | "once" | "after")
        && let Some(when) = physical_cue(g, name)
    {
        return Some(when);
    }
    if matches!(key, "in" | "after")
        && let Some(n) = dream_layers::duration_seconds(name)
    {
        return Some(When::Seconds(n));
    }
    if matches!(key, "as" | "when" | "while") {
        for prefix in [
            "they prepare to ",
            "they prepare for ",
            "they get ready to ",
            "they get ready for ",
            "the guests gather for ",
            "the couple prepares to ",
        ] {
            if let Some(id) = name.strip_prefix(prefix).and_then(cue) {
                return Some(When::Assemble(id.to_string()));
            }
        }
    }
    if !matches!(key, "after" | "when" | "once" | "at" | "during" | "as") {
        return None;
    }
    let mut start = matches!(key, "during" | "as" | "at");
    let mut name = name;
    if let Some(s) = name.strip_prefix("the start of ") {
        name = s;
        start = true;
    }
    if let Some(s) = name.strip_prefix("the end of ") {
        name = s;
        start = false;
    }
    for word in [
        " starts",
        " begins",
        " kicks off",
        " ends",
        " finishes",
        " is over",
        " is done",
        " is taken",
        " is finished",
        " has finished",
        " wraps up",
    ] {
        if let Some(base) = name.strip_suffix(word) {
            name = base;
            start = matches!(word, " starts" | " begins" | " kicks off");
            break;
        }
    }
    let id = cue(name)?.to_string();
    Some(if start {
        When::Start(id)
    } else {
        When::Finish(id)
    })
}

// Accept either word order. Match the entire condition, preferring
// "when the photo is taken" over the shorter "when the photo".
fn split_timing<'a>(g: &Game, s: &'a str) -> Option<(When, &'a str)> {
    let split = |i: usize| {
        let a = s[..i].trim_end_matches([',', ' ', ':']);
        let b = s[i..].trim_start_matches([',', ' ', ':']);
        if a.is_empty() || b.is_empty() {
            return None;
        }
        Some((a, b))
    };
    for (i, _) in s.match_indices([' ', ',', ':']).rev() {
        let Some((a, b)) = split(i) else { continue };
        if let Some(t) = timing(g, a) {
            return Some((t, b));
        }
    }
    for (i, _) in s.match_indices([' ', ',', ':']) {
        let Some((a, b)) = split(i) else { continue };
        if let Some(t) = timing(g, b) {
            return Some((t, a));
        }
    }
    None
}

pub fn clears_queue(text: &str) -> bool {
    let s = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let s = s.trim_end_matches(['.', '!', ',']);
    matches!(
        s.strip_prefix("please ").unwrap_or(s),
        "clear queue" | "clear the queue" | "cancel queue" | "cancel all queued events"
    )
}

impl Game {
    pub fn clear_queue(&mut self, backlog: usize) -> String {
        let n = self.queue.jobs.len() + backlog;
        self.queue.jobs.clear();
        self.history.clear_queued_puzzles();
        let reply = match n {
            0 => "Nothing queued.".to_owned(),
            1 => "Cleared one queued change.".to_owned(),
            _ => format!("Cleared {n} queued changes."),
        };
        self.notice(
            if n == 0 {
                Stage::Unchanged
            } else {
                Stage::Cancelled
            },
            &reply,
        );
        reply
    }
    pub fn queue_request(&mut self, text: &str, offline: bool) -> Option<Result<String>> {
        let original = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let original = original.trim_end_matches(['.', '!', ',']);
        let clean = original.to_ascii_lowercase();
        let s = clean.as_str();
        let s = s.strip_prefix("please ").unwrap_or(s);
        if s.starts_with("js:") {
            return None;
        }
        if matches!(
            s,
            "queue"
                | "list queue"
                | "show queue"
                | "show the queue"
                | "what's queued?"
                | "what’s queued?"
        ) {
            let list = self.queue.labels(self.step_no).collect::<Vec<_>>();
            if list.is_empty() {
                self.notice(Stage::Reply, "Nothing scheduled.");
            }
            return Some(Ok(if list.is_empty() {
                "Nothing queued.".into()
            } else {
                list.join("\n")
            }));
        }
        if clears_queue(s) {
            return Some(Ok(self.clear_queue(0)));
        }
        if let Some(tail) = s.strip_prefix("cancel ") {
            let key = tail.trim_start_matches("queued ").trim_start_matches('#');
            let id = if matches!(key, "last" | "last change") {
                self.queue.jobs.last().map(|j| j.id)
            } else {
                key.parse().ok()
            };
            if let Some(id) = id {
                return Some(
                    self.remove_job(id)
                        .context("No such queued change.")
                        .map(|order| {
                            self.notice(Stage::Cancelled, &order);
                            format!("Cancelled · {order}")
                        }),
                );
            }
            if matches!(key, "last" | "last change") {
                return Some(Err(anyhow::anyhow!("Nothing scheduled to cancel.")));
            }
        }
        let asking = ["can you ", "could you ", "would you "]
            .iter()
            .find_map(|p| s.strip_prefix(p));
        let s = asking.map_or(s, |x| x.trim_end_matches('?'));
        let s = s.strip_prefix("please ").unwrap_or(s);
        if s.ends_with('?')
            || s.starts_with("don't ")
            || s.starts_with("don’t ")
            || s.starts_with("do not ")
        {
            return None;
        }
        let explicit = s
            .strip_prefix("queue ")
            .or_else(|| s.strip_prefix("schedule "));
        let s = explicit.unwrap_or(s);
        // "Release the train in 30s" sets the railway's clock immediately.
        if self.set.depth == Depth::Platform
            && s.contains(" in ")
            && explicit.is_none()
            && !s.starts_with("in ")
            && !s.starts_with("after ")
            && !s.contains(" after ")
            && std::iter::once(s)
                .chain(s.match_indices(" and ").map(|(i, _)| &s[i + 5..]))
                .chain(s.match_indices(", ").map(|(i, _)| &s[i + 2..]))
                .any(|clause| Departure::request(clause.trim_start_matches("then ")).is_some())
        {
            return None;
        }
        // Read keywords in lower case but preserve names and quoted text for
        // the Architect and the player. Prefixes and punctuation are ASCII.
        let original = if asking.is_some() {
            original.trim_end_matches('?')
        } else {
            original
        };
        let raw = &original[original.len() - s.len()..];
        let (when, display) = if let Some(pair) = split_timing(self, raw) {
            pair
        } else if explicit.is_some() {
            let when = if self.set.depth == Depth::Platform && self.set.shoot.is_some() {
                When::Finish("portrait".into())
            } else {
                self.director
                    .current
                    .as_ref()
                    .map_or(When::Next, |run| When::Finish(run.cue.id.clone()))
            };
            (when, raw)
        } else {
            return None;
        };
        let action = display.to_lowercase();
        let action = action.strip_prefix("please ").unwrap_or(&action);
        // Never turn a missing action or malformed count into an order
        // for the shorter "when I cross the portal" prefix.
        if matches!(when, When::Cross(1))
            && (matches!(action, "once" | "twice")
                || action.split_whitespace().nth(1) == Some("times"))
        {
            return None;
        }
        // A single reservation strips its timing from the model prompt.
        // Send sequences intact so every cue can be prepared in one call.
        let timed = |s: &str| timing(self, s).is_some() || split_timing(self, s).is_some();
        let multiple = timed(action)
            || action
                .split([',', ';'])
                .flat_map(|s| s.split(" and "))
                .flat_map(|s| s.split(" then "))
                .any(|s| s != action && timed(s.trim().trim_start_matches("then ")));
        if multiple && !offline {
            return None;
        }
        // An unfamiliar action may include its own setup, e.g. "fold the
        // city and make it snow when the fold settles". Keep it intact.
        // A live order reserves only a clock here. The model writes its
        // action even when the exact wording is in the offline vocabulary.
        let local = if offline {
            self.local_rule(action, None)
        } else {
            None
        };
        // "Hide that car now and bring it back in five seconds" has
        // immediate work as well as a timer. Let the Architect prepare
        // the full plan, leaving ordinary single delayed orders intact.
        if !offline
            && (action.contains(" then ")
                || action.split_whitespace().any(|word| {
                    matches!(
                        word.trim_matches([',', ';']),
                        "now" | "immediately" | "first" | "instantly"
                    )
                })
                || (raw.starts_with(display)
                    && (action.contains(" and ") || action.contains([';', ','])))
                || action.contains(" and bring it back")
                || action.contains(" and restore it"))
        {
            return None;
        }
        if !offline
            && local.is_none()
            && matches!(
                when,
                When::Lap(_) | When::Cross(_) | When::Arrival(_) | When::Fold
            )
        {
            let modifiers = [
                "and", "then", "unless", "if", "after", "when", "not", "don't", "don’t",
            ];
            if action.contains([',', ';'])
                || action
                    .split_whitespace()
                    .any(|word| modifiers.contains(&word))
            {
                return None;
            }
        }
        // A missed or unknown cue may be a request to create the
        // performance. Let the live model see the complete request.
        if !offline
            && (self.order_due(&when, None).is_err() || self.check_slots(1, &self.mood).is_err())
        {
            return None;
        }
        Some((|| {
            ensure!(!multiple, "Use one time per queued change.");
            let rule = local.transpose()?.map(|(code, weight)| Rule {
                origin: None,
                code,
                weight,
                model: false,
                trigger: None,
            });
            ensure!(
                !offline || rule.is_some(),
                "That action needs a live Architect. Nothing queued."
            );
            // Local rules already contain exact placement coordinates.
            let aim = if rule.is_none() {
                Aim::requested(self, display)
            } else {
                None
            };
            self.check_slots(1, &self.mood)?;
            let due = self.order_due(&when, None)?;
            if let Some(rule) = &rule {
                self.validate_plan(None, &when, rule, display, aim.as_ref())?;
            }
            Ok(self.enqueue(when, due, display.into(), rule, aim, Some(text)))
        })())
    }

    fn check_slots(&self, count: usize, next: &Mood) -> Result<()> {
        let kept = self
            .queue
            .jobs
            .iter()
            .filter(|j| !j.unhooked(&self.mood.environment, &next.environment))
            .count();
        ensure!(self.r.outcome == 0, "The dream is over.");
        ensure!(
            count > 0 && kept + count <= CAPACITY,
            "Only eight changes fit in the queue. Cancel one first."
        );
        ensure!(
            self.queue.next.checked_add(count as u32).is_some(),
            "Too many orders."
        );
        Ok(())
    }

    fn order_due(&self, when: &When, setup: Option<&Direction>) -> Result<Option<u32>> {
        Ok(match when {
            When::Cross(n) => {
                ensure!(*n > 0, "Choose a positive number of crossings.");
                None
            }
            When::Room(n) => {
                ensure!(
                    [*n / 100, *n / 10 % 10, *n % 10]
                        .into_iter()
                        .all(|d| (1..=5).contains(&d)),
                    "Use a three-digit lobby number with digits 1 to 5."
                );
                None
            }
            When::Lap(n) => {
                ensure!(*n > 0, "Choose a positive lap number.");
                None
            }
            When::Arrival(name) => {
                ensure!(
                    (1..=36).contains(&name.len())
                        && name.trim() == name
                        && !name.contains(char::is_control),
                    "Use a mover name of 1 to 36 bytes."
                );
                None
            }
            When::Align(_) | When::Fold => None,
            When::Next => Some(self.step_no),
            When::Seconds(n) => {
                ensure!((1..=3600).contains(n), "Use a delay of 1 to 3600 seconds.");
                let due = self
                    .step_no
                    .checked_add(n * 60)
                    .context("Timer too long.")?;
                ensure!(
                    due < (self.r.deadline as u32).saturating_mul(2),
                    "The dream ends before that timer."
                );
                Some(due)
            }
            When::Assemble(id) | When::Start(id) | When::Finish(id) => {
                let event = BOOK.events.get(id).context("Unknown performance.")?;
                let started = if self.set.depth == Depth::Platform && id == "portrait" {
                    ensure!(
                        self.contract().is_some_and(|c| c.idea().is_none()),
                        "Mira already has the picture."
                    );
                    ensure!(
                        !matches!(when, When::Assemble(_)),
                        "Use the start of the countdown here."
                    );
                    self.set.countdown_started
                } else {
                    ensure!(
                        self.set.depth == Depth::Hotel,
                        "Wedding events happen at the hotel. Use a timer here."
                    );
                    let active = self.director.current.as_ref().filter(|r| r.cue.id == *id);
                    if let Some(d) = setup {
                        if d.op == "stage" && d.id == *id {
                            return Ok(None);
                        }
                        ensure!(
                            !(d.op == "cancel" && d.id == *id
                                || d.op == "stage" && active.is_some()),
                            "The setup cancels the requested cue."
                        );
                    }
                    let future = self.director.pending.iter().any(|c| c.id == *id);
                    ensure!(
                        active.is_some() || future,
                        "{} isn't scheduled in this layer.",
                        event.title
                    );
                    active.is_some_and(|r| r.started)
                };
                ensure!(
                    matches!(when, When::Finish(_)) || !started,
                    "{} has already started.",
                    event.title
                );
                None
            }
        })
    }

    fn enqueue(
        &mut self,
        when: When,
        due: Option<u32>,
        action: String,
        rule: Option<Rule>,
        aim: Option<Aim>,
        original: Option<&str>,
    ) -> String {
        self.queue.next += 1;
        let job = Job {
            id: self.queue.next,
            original: original
                .filter(|_| rule.is_none())
                .map(|text| (std::time::Instant::now(), text.to_owned())),
            when,
            action,
            aim,
            due,
            rule,
            waiting_for_floor: false,
            start_crossings: self.crossings,
            aligned_since: None,
        };
        let status = if job.rule.is_some() {
            "Queued"
        } else {
            "Preparing"
        };
        let reply = format!("{status} {}", job.label(self.step_no));
        self.queue.jobs.push(job);
        reply
    }

    fn evaluate_rule(
        &self,
        base: &Mood,
        code: &str,
        preparing: bool,
        aim: Option<&Aim>,
        trigger: Option<Trigger>,
    ) -> Result<Change> {
        let mut change = Change::evaluate(base, code, preparing, Some(self), aim)?;
        for edit in &mut change.edits {
            if let crate::data::Edit::Launch { payload } = edit {
                payload.trigger = trigger;
            }
        }
        Ok(change)
    }
    fn validate_plan(
        &self,
        setup: Option<&Change>,
        when: &When,
        rule: &Rule,
        request: &str,
        aim: Option<&Aim>,
    ) -> Result<()> {
        let base = setup.map_or(&self.mood, |c| &c.w);
        if let When::Align(a) = when {
            a.validate(&base.environment.motion)?;
        }
        ensure!(
            !rule.code.trim().is_empty(),
            "Supply a non-empty rule body."
        );
        let change = self.evaluate_rule(base, &rule.code, true, aim, rule.trigger)?;
        self.validate_trigger(when, &change, setup)?;
        if rule.model {
            self.validate_personal_target(request, &change.edits)?;
            Self::check_speech(base, &change, request)?;
            self.rehearse(base, &change, aim)?;
        }
        Ok(())
    }

    // A branch can select a different direction when evaluated at release.
    // Apply these restrictions to both the prepared and the actual rule.
    fn validate_trigger(&self, when: &When, change: &Change, setup: Option<&Change>) -> Result<()> {
        self.check_layer_rule(change)?;
        self.check_optics(&change.edits, setup)?;
        self.check_landscape(&change.w)?;
        crate::portal::validate(&change.w.environment.portals, self.hotel.bounds)
            .map_err(anyhow::Error::msg)?;
        // Admission checks use the future fixtures, not the old chandeliers.
        // Occupancy is rechecked when the order actually fires.
        let stage = self
            .restage(&change.w)
            .then(|| self.staged_hotel(&change.w));
        if let Some(h) = &stage {
            h.fixtures.validate()?;
            if !change.w.environment.portals.is_empty() {
                let mut solids = h.solids.clone();
                // A scheduled build has no final position. Keep checking every
                // explicit edit in the same rule, including a fixed new wall.
                if let crate::data::Placement::Pending(slots) = &change.placement {
                    let mut ranges: Vec<_> = slots
                        .iter()
                        .map(|&i| h.prop_solids.get(i).cloned().context("Missing staged prop"))
                        .collect::<Result<_>>()?;
                    ranges.sort_unstable_by_key(|r| std::cmp::Reverse(r.start));
                    for range in ranges {
                        solids.drain(range);
                    }
                }
                let nav = crate::navigation::Routes::within(solids, &[], h.bounds)?;
                crate::portal::approaches(&change.w.environment.portals, &nav)?;
            }
        }
        let next = self.prepare_fleet(&change.w, stage.as_ref())?;
        let landing = self.prepare_excursion(
            &change.edits,
            &change.w,
            next.as_ref().unwrap_or(&self.fleet),
        )?;
        self.check_flight(&change.edits, landing.as_ref(), setup)?;
        ensure!(
            change.deferred.is_none(),
            "A queued effect cannot schedule another rule."
        );
        let trigger = match when {
            When::Assemble(id) | When::Start(id) | When::Finish(id) => Some(id.as_str()),
            _ => None,
        };
        self.check_film_edit(&change.edits)?;
        ensure!(
            change.train.is_none() || self.set.depth == Depth::Platform,
            "There is no train here."
        );
        if let Some(d) = &change.direction {
            ensure!(
                self.set.depth == Depth::Hotel,
                "Hotel events cannot be called from here."
            );
            ensure!(
                !matches!(when, When::Assemble(_)) || d.op != "stage",
                "The performers need the floor. Schedule the other event after this one."
            );
            ensure!(
                trigger != Some(&d.id),
                "The trigger is already scheduled. Supply only the change to make."
            );
        }
        if change.picture.is_some() {
            ensure!(
                change.edits.is_empty(),
                "Start the photograph in its own step."
            );
            ensure!(
                self.set.depth == Depth::Platform && trigger != Some("portrait"),
                "That would repeat the photograph."
            );
        }
        Ok(())
    }

    pub fn prepare_job(&mut self, id: u32, code: &str, weight: usize) -> Result<String> {
        let index = self
            .queue
            .jobs
            .iter()
            .position(|j| j.id == id && j.rule.is_none())
            .context("This order has been withdrawn.")?;
        let job = &self.queue.jobs[index];
        if let Some(aim) = &job.aim {
            aim.validate(self)?;
        }
        let rule = Rule {
            origin: None,
            code: code.into(),
            weight,
            model: true,
            trigger: None,
        };
        self.validate_plan(None, &job.when, &rule, &job.action, job.aim.as_ref())?;
        self.queue.jobs[index].rule = Some(rule);
        let label = format!("Queued {}", self.queue.jobs[index].label(self.step_no));
        self.record("Queue", &label);
        self.record("Prepared rule", code);
        self.dialogue.streaming(Channel::Architect, &label);
        Ok(label)
    }

    fn remove_job(&mut self, id: u32) -> Option<String> {
        let i = self.queue.jobs.iter().position(|j| j.id == id)?;
        let job = self.queue.jobs.remove(i);
        Some(format!(
            "#{id} · {}",
            crate::dialogue::brief(&job.action, 72)
        ))
    }

    pub(crate) fn fallback_job(&mut self, id: u32, why: &str) {
        let Some(job) = self
            .queue
            .jobs
            .iter()
            .find(|j| j.id == id && j.rule.is_none())
        else {
            return;
        };
        let Some(Ok((code, weight))) =
            self.local_rule(&job.action.to_lowercase(), job.aim.as_ref())
        else {
            self.fail_job(id, why);
            return;
        };
        match self.prepare_job(id, &code, weight) {
            Ok(line) => {
                let label = format!("Local fallback · {line}");
                self.record("Local fallback", why);
                self.notice(Stage::Reply, &label);
                self.dialogue.streaming(Channel::Architect, &label);
            }
            Err(error) => self.fail_job(id, &error.to_string()),
        }
    }
    pub fn fail_job(&mut self, id: u32, why: &str) {
        self.skip_job(id, Stage::Failed, why);
    }

    fn skip_job(&mut self, id: u32, stage: Stage, why: &str) {
        if let Some(order) = self.remove_job(id) {
            let detail = format!("{why} · {order}");
            let msg = format!("{} · {detail}", stage.title());
            self.record("Queue", &msg);
            self.dialogue.streaming(Channel::Architect, &msg);
            self.notice(stage, &detail);
        }
    }

    pub fn cue_started(&mut self, id: &str) {
        // Preparation is a window, not a signal we can replay after the start.
        while let Some(job) = self
            .queue
            .jobs
            .iter()
            .find(|j| matches!(&j.when, When::Assemble(n) if n == id))
        {
            self.fail_job(
                job.id,
                &format!("Too late · {} has started.", BOOK.events[id].title),
            );
        }
        self.queue.release(id, true, self.step_no);
    }
    pub fn cue_stopped(&mut self, id: &str, finished: bool) {
        if finished {
            self.queue.release(id, false, self.step_no);
        }
        while let Some(j) = self.queue.jobs.iter().find(|j| {
            matches!(&j.when, When::Assemble(n) if n == id)
                || (j.due.is_none() && matches!(&j.when,When::Start(n)|When::Finish(n) if n==id))
        }) {
            self.skip_job(
                j.id,
                Stage::Cancelled,
                &format!(
                    "{} did not {}.",
                    BOOK.events[id].title,
                    if matches!(j.when, When::Start(_) | When::Assemble(_)) {
                        "start"
                    } else {
                        "finish"
                    }
                ),
            );
        }
    }

    pub fn run_queue(&mut self) {
        // Latch all observed completions before applying anything. The first
        // order may unfold the city or take the walker off the staircase.
        for i in 0..self.queue.jobs.len() {
            let job = &self.queue.jobs[i];
            if let When::Align(a) = &job.when
                && job.due.is_none()
            {
                let visible = a.observed(self);
                let job = &mut self.queue.jobs[i];
                if visible {
                    let first = *job.aligned_since.get_or_insert(self.step_no);
                    if self.step_no.saturating_sub(first) >= 14 {
                        job.due = Some(self.step_no);
                    }
                } else {
                    job.aligned_since = None;
                }
                continue;
            }
            if job.due.is_none()
                && match &job.when {
                    When::Cross(n) => self.crossings.saturating_sub(job.start_crossings) >= *n,
                    When::Room(n) => self.excursion.as_ref().and_then(|e| e.lobby()) == Some(*n),
                    When::Lap(n) => self.excursion.as_ref().is_some_and(|e| e.circuits() >= *n),
                    When::Arrival(name) => self.arrived(name),
                    When::Fold => self.folded(),
                    _ => false,
                }
            {
                self.queue.jobs[i].due = Some(self.step_no);
            }
        }
        // Keep submission order for the same cue even if the first plan is
        // still being composed. An unrelated timer need not wait for it.
        let mut i = 0;
        while i < self.queue.jobs.len() && self.r.outcome == 0 {
            // Follow the cast through interruptions or a postponement. Merely
            // reaching the scheduled time is not proof of an assembly.
            if let When::Assemble(id) = &self.queue.jobs[i].when {
                self.queue.jobs[i].due = self
                    .director
                    .current
                    .as_ref()
                    .filter(|run| {
                        &run.cue.id == id
                            && !run.started
                            && run.phase == crate::events::Phase::Assembling
                    })
                    .map(|_| self.step_no);
            }
            let job = &self.queue.jobs[i];
            if job.rule.is_none()
                || job.due.is_none_or(|t| t > self.step_no)
                || (job.waiting_for_floor && self.director.current.is_some())
                || self.queue.jobs[..i].iter().any(|earlier| {
                    earlier.rule.is_none()
                        && earlier.due == job.due
                        && (earlier.when == job.when
                            || matches!(
                                (&earlier.when, &job.when),
                                (When::Seconds(_), When::Seconds(_))
                            ))
                })
            {
                i += 1;
                continue;
            }
            if let Some(aim) = &job.aim
                && let Err(error) = aim.validate(self)
            {
                self.fail_job(job.id, &error.to_string());
                continue;
            }
            let rule = job.rule.as_ref().unwrap();
            let change = self
                .evaluate_rule(
                    &self.mood,
                    &rule.code,
                    false,
                    job.aim.as_ref(),
                    rule.trigger,
                )
                .and_then(|c| {
                    self.validate_trigger(&job.when, &c, None)?;
                    if let Some(d) = &c.direction
                        && d.op == "stage"
                        && self
                            .director
                            .current
                            .as_ref()
                            .is_some_and(|r| r.cue.id == d.id)
                    {
                        bail!("{} is already underway.", BOOK.events[&d.id].title);
                    }
                    Ok(c)
                });
            // Waiting for an occupied floor is independent of the cue that
            // released this order. Even a cancellation will free the floor.
            if let Ok(c) = &change
                && c.direction.as_ref().is_some_and(|d| d.op == "stage")
                && self.director.current.is_some()
            {
                let waiting = &mut self.queue.jobs[i];
                waiting.waiting_for_floor = true;
                let line = format!("Waiting {}", waiting.label(self.step_no));
                self.record("Queue", &line);
                i += 1;
                continue;
            }
            let job = self.queue.jobs.remove(i);
            let rule = job.rule.unwrap();
            let applied = change.and_then(|mut c| {
                if let Some(d) = &mut c.direction {
                    d.queued = true;
                }
                self.commit_rule(
                    c,
                    &rule.code,
                    rule.weight,
                    rule.model.then_some(job.action.as_str()),
                    job.aim.as_ref(),
                )
            });
            let (status, line) = match applied {
                Ok((stage, line)) => {
                    if let When::Align(a) = &job.when
                        && matches!(stage, Stage::Applied | Stage::Partial)
                    {
                        let now = self.ui_tick();
                        self.construction.flux.reveal(now, a.target);
                        if let Some(slot) = rule.origin.and_then(|s| s.clue(self)) {
                            self.inspect(slot);
                        }
                    }
                    (stage.title(), line)
                }
                Err(e) => {
                    self.notice(Stage::Failed, &format!("#{} · {}", job.id, e));
                    ("Skipped", e.to_string())
                }
            };
            let line = format!("{status} #{} · {line}", job.id);
            self.listen(Channel::Architect, &job.action, &line);
            // Stage/cancel may have removed other pending jobs.
            i = 0;
        }
    }

    fn check_speech(base: &Mood, change: &Change, request: &str) -> Result<()> {
        if base.news == change.w.news {
            return Ok(());
        }
        let mut physical = change.w.clone();
        physical.news = base.news.clone();
        let only_speech = physical == *base
            && change.train.is_none()
            && change.picture.is_none()
            && change.lamp.is_none()
            && change.edits.is_empty()
            && change.moves.is_empty()
            && change.direction.is_none();
        let request = request.to_lowercase();
        if only_speech
            && ![
                "announce",
                "say",
                "tell",
                "broadcast",
                "rumor",
                "rumour",
                "invite",
                "warn",
                "whisper",
                "shout",
                "ask",
                "pretend",
            ]
            .iter()
            .any(|w| request.contains(w))
        {
            bail!(
                "An announcement cannot substitute for physical change. Use a supported operation or explain the limitation."
            );
        }
        Ok(())
    }

    /// Reparse each body against this instant's world. Never commit the
    /// stale snapshot used to prepare it, including geometry or props.
    pub fn execute_rule(
        &mut self,
        code: &str,
        weight: usize,
        request: Option<&str>,
    ) -> Result<(String, Option<u32>)> {
        self.execute_aimed_rule(code, weight, request, None)
    }

    pub(crate) fn execute_aimed_rule(
        &mut self,
        code: &str,
        weight: usize,
        request: Option<&str>,
        aim: Option<&Aim>,
    ) -> Result<(String, Option<u32>)> {
        self.execute_with_trigger(code, weight, request, aim, None)
    }

    pub(crate) fn execute_with_trigger(
        &mut self,
        code: &str,
        weight: usize,
        request: Option<&str>,
        aim: Option<&Aim>,
        trigger: Option<Trigger>,
    ) -> Result<(String, Option<u32>)> {
        if let Some(aim) = aim {
            aim.validate(self)?;
        }
        let mut change = self.evaluate_rule(&self.mood, code, false, aim, trigger)?;
        if request.is_some() {
            self.rehearse(&self.mood, &change, aim)?;
        }
        let Some(plans) = change.deferred.take() else {
            let (_, line) = self.commit_rule(change, code, weight, request, aim)?;
            return Ok((line, None));
        };
        if let Some(text) = request {
            self.validate_personal_target(text, &change.edits)?;
        }
        let origin = crate::studies::authored(code);
        // Reopening an installation before its room cues have played
        // should leave even a partially spent set of clocks alone. The
        // original history step still owns every remaining action.
        if let Some(study) = origin
            && self.queue.jobs.iter().any(|job| {
                matches!(job.when, When::Room(_))
                    && !job.unhooked(&self.mood.environment, &change.w.environment)
                    && job
                        .rule
                        .as_ref()
                        .and_then(|r| r.origin)
                        .is_some_and(|s| std::ptr::eq(s, study))
            })
        {
            if self.excursion.as_ref().and_then(|e| e.lift()).is_none() {
                let (_, line) = self.commit_rule(change, code, weight, request, aim)?;
                return Ok((line, None));
            }
            let line = format!("{} is already waiting for you.", study.title);
            self.notice(Stage::Unchanged, &line);
            return Ok((line, None));
        }
        // Preflight as a unit. Each body may depend on the setup, but cues
        // can arrive in any order. Never pre-apply one pending body to another.
        self.check_slots(plans.len(), &change.w)?;
        let mut pending = Vec::with_capacity(plans.len());
        for Plan {
            when,
            code,
            caption,
        } in plans
        {
            let due = self.order_due(&when, change.direction.as_ref())?;
            let label = request.or(caption.as_deref()).unwrap_or(&code).to_owned();
            let rule = Rule {
                origin,
                code,
                weight,
                model: request.is_some(),
                trigger,
            };
            self.validate_plan(Some(&change), &when, &rule, &label, aim)?;
            if matches!(when, When::Align(_)) {
                let repeated = self.queue.jobs.iter().any(|j| {
                    j.when == when
                        && j.rule.as_ref().is_some_and(|r| r.code == rule.code)
                        && !j.unhooked(&self.mood.environment, &change.w.environment)
                });
                let twice = pending
                    .iter()
                    .any(|(w, _, _, r): &(_, _, _, Rule)| *w == when && r.code == rule.code);
                ensure!(
                    !repeated && !twice,
                    "That alignment reward is already armed."
                );
            }
            pending.push((when, due, label, rule));
        }
        let mut lines = Vec::new();
        let mark = self.history.mark();
        if change.changes(&self.mood) {
            let (_, line) = self.commit_rule(change, code, weight, request, aim)?;
            lines.push(line);
        }
        let follow_up = aim.map(|a| a.after_setup(self));
        let first = self.queue.next + 1;
        for (when, due, label, rule) in pending {
            lines.push(self.enqueue(when, due, label, Some(rule), follow_up.clone(), None));
        }
        self.history.bind(mark, first..=self.queue.next);
        Ok((lines.join("\n"), Some(self.queue.next)))
    }

    fn commit_rule(
        &mut self,
        mut change: Change,
        code: &str,
        weight: usize,
        request: Option<&str>,
        aim: Option<&Aim>,
    ) -> Result<(Stage, String)> {
        if let Some(aim) = aim {
            aim.bind_candle(&mut change)?;
        }
        let mut adjusted = None;
        if let Some(text) = request {
            self.validate_personal_target(text, &change.edits)?;
            Self::check_speech(&self.mood, &change, text)?;
            let request = text.to_lowercase();
            if !request.contains("exactly") && !request.contains("precisely") {
                let aisle = crate::transit::fit_request(
                    &self.mood.environment.motion,
                    &mut change.w.environment.motion,
                    &request,
                );
                crate::transit::intent::validate_motion(
                    &self.mood.environment.motion,
                    &change.w.environment.motion,
                    &request,
                )?;
                adjusted = self.accommodate(&mut change)?;
                if !aisle && adjusted.is_none() && crate::studies::authored(code).is_none() {
                    adjusted = self.place_motion(&mut change, &request, aim)?;
                }
                // Fitting may change paths or relocate mounted assemblies.
                for m in &change.w.environment.motion {
                    m.validate_mount(&change.w.props)?;
                }
                if aisle {
                    adjusted = Some(format!(
                        "{}Fitted the flight to a clear span of the aisle.",
                        adjusted.map(|s| s + " ").unwrap_or_default()
                    ));
                }
            }
        }
        let (stage, mut result) = self.apply_change(change, weight)?;
        self.record("Rule", code);
        if let Some(place) = adjusted {
            self.record("Placement", &place);
            result.push(' ');
            result.push_str(&place);
        }
        Ok((stage, result))
    }
}
