//! The Architect prepares a rule, but only the simulation may release it.
//! An order belongs to one layer. Pausing or visiting a deeper dream freezes it.
use crate::{
    construction::{Stage, Ticket, Work},
    data::{BOOK, Change},
    game::{Channel, Game},
};
use anyhow::{Context, Result, bail, ensure};
use dream_layers::{Departure, Depth};
use serde::Deserialize;

#[derive(Debug, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum When {
    Assemble(String),
    Start(String),
    Finish(String),
    Seconds(u32),
    #[serde(skip)]
    Next,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub when: When,
    pub code: String,
}

struct Rule {
    code: String,
    weight: usize,
    model: bool,
}

struct Job {
    id: u32,
    action: String,
    when: When,
    due: Option<u32>,
    rule: Option<Rule>,
    waiting_for_floor: bool,
}

impl Job {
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
    pub fn labels(&self, now: u32) -> impl Iterator<Item = String> {
        self.jobs.iter().map(move |j| {
            let mut label = j.label(now);
            if j.rule.is_none() && j.due.is_none_or(|t| t > now) {
                label.push_str("  ·  preparing");
            }
            label
        })
    }
    pub fn unprepared(&self) -> Option<(u32, String)> {
        self.jobs
            .iter()
            .find(|j| j.rule.is_none())
            .map(|j| (j.id, j.action.clone()))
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

fn timing(s: &str) -> Option<When> {
    let s = s.to_ascii_lowercase();
    let (key, name) = s.split_once(' ')?;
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
fn split_timing(s: &str) -> Option<(When, &str)> {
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
        if let Some(t) = timing(a) {
            return Some((t, b));
        }
    }
    for (i, _) in s.match_indices([' ', ',', ':']) {
        let Some((a, b)) = split(i) else { continue };
        if let Some(t) = timing(b) {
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
        let (when, display) = if let Some(pair) = split_timing(raw) {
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
        let action = display.to_ascii_lowercase();
        let action = action.strip_prefix("please ").unwrap_or(&action);
        Some((|| {
            ensure!(
                timing(action).is_none() && split_timing(action).is_none(),
                "Use one time per queued change."
            );
            let rule = self
                .local_rule(action)
                .transpose()?
                .map(|(code, weight)| Rule {
                    code,
                    weight,
                    model: false,
                });
            ensure!(
                !offline || rule.is_some(),
                "That action needs a live Architect. Nothing queued."
            );
            self.enqueue(when, display, rule)
        })())
    }

    fn enqueue(&mut self, when: When, action: &str, rule: Option<Rule>) -> Result<String> {
        ensure!(self.r.outcome == 0, "The dream is over.");
        ensure!(
            self.queue.jobs.len() < 8,
            "Eight changes are queued. Cancel one first."
        );
        let due = match &when {
            When::Next => Some(self.step_no),
            When::Seconds(n) => {
                ensure!((1..=3600).contains(n), "Use a delay of 1 to 3600 seconds.");
                let due = self.step_no + n * 60;
                ensure!(
                    due < (self.r.deadline as u32) * 2,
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
        };
        if let Some(rule) = &rule {
            self.validate_plan(&when, rule, action)?;
        }
        self.queue.next += 1;
        let job = Job {
            id: self.queue.next,
            when,
            action: action.into(),
            due,
            rule,
            waiting_for_floor: false,
        };
        let status = if job.rule.is_some() {
            "Queued"
        } else {
            "Preparing"
        };
        let reply = format!("{status} {}", job.label(self.step_no));
        self.queue.jobs.push(job);
        Ok(reply)
    }

    fn validate_plan(&self, when: &When, rule: &Rule, request: &str) -> Result<()> {
        let change = Change::evaluate(&self.mood, &rule.code, true)?;
        self.validate_trigger(when, &change)?;
        if rule.model {
            self.check_speech(&change, request)?;
        }
        Ok(())
    }

    // A branch can select a different direction when evaluated at release.
    // Apply these restrictions to both the prepared and the actual rule.
    fn validate_trigger(&self, when: &When, change: &Change) -> Result<()> {
        ensure!(
            change.deferred.is_none(),
            "A queued effect cannot schedule another rule."
        );
        let trigger = match when {
            When::Assemble(id) | When::Start(id) | When::Finish(id) => Some(id.as_str()),
            _ => None,
        };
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
        let rule = Rule {
            code: code.into(),
            weight,
            model: true,
        };
        self.validate_plan(&job.when, &rule, &job.action)?;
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
            let change =
                Change::parse(&self.mood, &job.rule.as_ref().unwrap().code).and_then(|c| {
                    self.validate_trigger(&job.when, &c)?;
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
                )
            });
            let (status, line) = match applied {
                Ok((stage, line)) => (stage.title(), line),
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

    fn check_speech(&self, change: &Change, request: &str) -> Result<()> {
        let mut physical = change.w.clone();
        physical.news = self.mood.news.clone();
        let only_speech = physical == self.mood
            && self.mood.news != change.w.news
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
        let mut change = Change::parse(&self.mood, code)?;
        if let Some(plan) = change.deferred.take() {
            let label = request.unwrap_or(&plan.code).to_owned();
            let line = self.enqueue(
                plan.when,
                &label,
                Some(Rule {
                    code: plan.code,
                    weight,
                    model: request.is_some(),
                }),
            )?;
            return Ok((line, Some(self.queue.next)));
        }
        let (_, line) = self.commit_rule(change, code, weight, request)?;
        Ok((line, None))
    }

    fn commit_rule(
        &mut self,
        mut change: Change,
        code: &str,
        weight: usize,
        request: Option<&str>,
    ) -> Result<(Stage, String)> {
        let mut adjusted = None;
        if let Some(text) = request {
            self.check_speech(&change, text)?;
            let request = text.to_lowercase();
            if !request.contains("exactly") && !request.contains("precisely") {
                adjusted = self.accommodate(&mut change)?;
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
