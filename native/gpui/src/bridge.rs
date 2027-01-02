//! One persistent native Rust provider bridge per speaker. Blocking pipe
//! operations run on worker threads. Only the game thread owns state and
//! grants tool actions.
use crate::{
    construction::{Stage, Ticket, Work},
    data::Resources,
    game::{Channel, Game},
    persona::Aim,
};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
#[cfg(any(test, feature = "ui-checks"))]
use std::sync::mpsc;
use std::{
    collections::{BTreeMap, VecDeque},
    env,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, SyncSender, TryRecvError},
    thread,
    time::{Duration, Instant},
};

mod backend;
mod diagnostic;
pub(crate) mod transport;
pub use backend::{Model, Models};
pub use diagnostic::agent_check;

#[derive(Clone, Copy, PartialEq, Eq)]
struct RequestContext {
    visit: Option<dream_layers::Visit>,
    dive_epoch: u64,
    direction: u32,
}
impl RequestContext {
    fn current(g: &Game, who: Channel) -> Self {
        Self {
            visit: g.visit(),
            dive_epoch: g.dives.epoch,
            direction: match who {
                Channel::Guest(i) => g.people[i].direction,
                Channel::Architect => 0,
            },
        }
    }
}

const MAX_DRAFTS: u8 = 3;

struct Turn {
    sent: Instant,
    first_ms: Option<u64>,
    context: RequestContext,
    retired: bool,
    started: u32,
    plan: Option<u32>,
    request: String,
    aim: Option<Aim>,
    response: String,
    receipt: Option<String>,
    epoch: u32,
    auto: bool,
    used: bool,
    drafts: u8,
    rejection: Option<String>,
    observing: Option<String>,
}
impl Turn {
    fn report(&self, g: &mut Game, who: Channel, model: backend::Model, status: &str) {
        let detail = json!({"role":who.name(),"model":model.id(),"automatic":self.auto,
            "status":status,"action":self.used,"first_ms":self.first_ms,
            "total_ms":self.sent.elapsed().as_millis() as u64});
        let now = g.time();
        if let Some(j) = &mut g.journal
            && let Err(e) = j.agent(now, g.set.depth, detail)
        {
            g.saving_failed(e);
        }
    }
    fn stale(&self, game: &Game, who: Channel) -> bool {
        self.retired
            || matches!(who, Channel::Guest(i) if !game.alive(i) || game.people[i].frozen())
            || RequestContext::current(game, who) != self.context
            || game.r.outcome != 0
            || (!self.used && self.plan.is_some_and(|id| !game.queue.contains(id)))
            || (self.auto
                && !self.used
                && matches!(who,Channel::Guest(i) if game.people[i].epoch!=self.epoch ||
                    game.people[i].observation!=self.observing))
    }
}
struct Backlog {
    context: RequestContext,
    text: String,
    aim: Option<Aim>,
    entered: Instant,
}

struct Session {
    model: backend::Model,
    completed: Option<bool>,
    last_used: Option<Instant>,
    _guard: Option<transport::Guard>,
    input: SyncSender<Value>,
    output: Receiver<Value>,
    turn: Option<Turn>,
    queued: VecDeque<Backlog>,
}
impl Session {
    fn connect(who: Channel, game: &Game, model: backend::Model) -> Result<Self> {
        let (input, output, guard) = transport::spawn(who, game, model)?;
        Ok(Self {
            model,
            completed: None,
            _guard: Some(guard),
            input,
            output,
            turn: None,
            last_used: None,
            queued: VecDeque::new(),
        })
    }
    #[cfg(test)]
    pub(super) fn from_channels(
        model: backend::Model,
        input: SyncSender<Value>,
        output: Receiver<Value>,
    ) -> Self {
        Self {
            model,
            completed: None,
            _guard: None,
            input,
            output,
            turn: None,
            last_used: None,
            queued: VecDeque::new(),
        }
    }
    fn send(&self, v: Value) -> Result<()> {
        self.input
            .try_send(v)
            .map_err(|_| anyhow::anyhow!("Bridge disconnected"))
    }
    fn begin(&mut self, g: &mut Game, who: Channel, text: &str, auto: bool) -> Result<()> {
        let aim = if who == Channel::Architect && !auto {
            Aim::requested(g, text)
        } else {
            None
        };
        self.begin_at(g, who, text, auto, aim)
    }
    fn begin_at(
        &mut self,
        g: &mut Game,
        who: Channel,
        text: &str,
        auto: bool,
        aim: Option<Aim>,
    ) -> Result<()> {
        if self.turn.is_some() {
            if !auto {
                self.queued
                    .retain(|r| r.context == RequestContext::current(g, who));
                if self.queued.len() >= 5 {
                    if who == Channel::Architect {
                        g.notice(
                            Stage::Failed,
                            "Five requests are waiting. Let one finish first.",
                        );
                    } else {
                        g.say("Let them answer first.", 2.);
                    }
                    return Ok(());
                }
                self.queued.push_back(Backlog {
                    context: RequestContext::current(g, who),
                    text: text.into(),
                    aim,
                    entered: Instant::now(),
                });
            }
            return Ok(());
        }
        let (epoch, observing) = if let Channel::Guest(i) = who {
            let until = g.ui_time() + 8.;
            let a = &mut g.people[i];
            if !auto {
                a.epoch += 1;
                g.dialogue.waiting[i] = until;
            }
            (a.epoch, a.observation.clone())
        } else {
            (0, None)
        };
        let fallback = match who {
            Channel::Guest(i) if !auto => g.challenge(i, text),
            _ => None,
        };
        let mut message = if aim.is_some() {
            g.prompt_aimed(who, text, auto, aim.as_ref())
        } else {
            g.prompt_for(who, text, auto)
        };
        if self.last_used.is_none() {
            message = g.dialogue.resume(who, message);
        }
        if who == Channel::Architect {
            g.dialogue.streaming(who, "");
        }
        self.last_used = Some(Instant::now());
        if let Err(error) = self.send(json!({"text":message})) {
            // The simulation already applied this confrontation. Replaying it
            // locally would charge for the same accusation twice.
            if let Some(line) = &fallback {
                confirm(g, who, text, line);
                return Ok(());
            }
            return Err(error);
        }
        self.turn = Some(Turn {
            sent: Instant::now(),
            first_ms: None,
            context: RequestContext::current(g, who),
            retired: false,
            started: g.ui_tick(),
            plan: None,
            request: text.into(),
            aim,
            response: String::new(),
            receipt: fallback,
            auto,
            used: false,
            drafts: 0,
            rejection: None,
            epoch,
            observing,
        });
        Ok(())
    }
    fn receive(&mut self, g: &mut Game, who: Channel) -> Result<()> {
        for _ in 0..48 {
            // A completed answer already in the pipe wins over timeout.
            // Active real time excludes Notes, pause and focus loss.
            let msg = match self.output.try_recv() {
                Ok(msg) => msg,
                Err(TryRecvError::Empty) => {
                    if self.turn.as_ref().is_some_and(|t| {
                        t.context == RequestContext::current(g, who)
                            && g.ui_tick().saturating_sub(t.started) > 50 * 60
                    }) {
                        bail!("Timed out");
                    }
                    break;
                }
                Err(TryRecvError::Disconnected) => bail!("Bridge closed"),
            };
            if msg.get("error").is_some() {
                bail!("Session unavailable");
            }
            let Some(turn) = &mut self.turn else { continue };
            // A layer can be left and revisited while a provider is still
            // streaming. Retire only work from old visits, never a new ask.
            self.queued.retain(|r| {
                r.context == RequestContext::current(g, who)
                    && g.r.outcome == 0
                    && !matches!(who, Channel::Guest(i) if !g.alive(i) || g.people[i].frozen())
            });
            let stale = turn.stale(g, who) || (turn.auto && !self.queued.is_empty());
            let mut msg = msg;
            if !stale
                && !turn.auto
                && matches!(who, Channel::Guest(_))
                && msg["action"] == "follow"
                && crate::guest::escort(&turn.request)
                && !crate::data::NAMES.iter().any(|name| {
                    msg["target"]
                        .as_str()
                        .is_some_and(|t| t.eq_ignore_ascii_case(name))
                })
            {
                // The visitor can call themselves anything. When a guest has
                // chosen to follow, resolve "me" to the actual moving actor.
                msg["target"] = json!("player");
            }
            if let Some(action) = msg["action"].as_str() {
                let prior = (who == Channel::Architect && turn.plan.is_none())
                    .then(|| g.mood.environment.clone());
                let exhausted = who == Channel::Architect && turn.drafts >= MAX_DRAFTS;
                let result = if stale || turn.used {
                    Err(anyhow::anyhow!("This turn has expired or already acted."))
                } else if exhausted {
                    Err(anyhow::anyhow!("No attempts left. Stop editing this turn."))
                } else {
                    if who == Channel::Architect {
                        turn.drafts += 1;
                    }
                    perform(g, who, turn, action, &msg)
                };
                let ok = result.is_ok();
                let mut answer = result.unwrap_or_else(|e| e.to_string());
                #[cfg(test)]
                if who == Channel::Architect && std::env::var_os("DREAM_TEST_TOOL_TRACE").is_some()
                {
                    eprintln!("Scene tick {}", g.step_no);
                    eprintln!(
                        "{}ms {} -> {} {}",
                        turn.sent.elapsed().as_millis(),
                        msg["code"],
                        ok,
                        answer
                    );
                }
                if ok {
                    turn.used = true;
                    turn.first_ms
                        .get_or_insert_with(|| turn.sent.elapsed().as_millis() as u64);
                    if !turn.auto {
                        turn.receipt = Some(receipt(g, who, action, &msg, &answer));
                        if who == Channel::Architect && turn.plan.is_none() {
                            // A turn can keep streaming for seconds after it
                            // acts. Surface the engine's receipt immediately.
                            g.dialogue.streaming(who, &answer);
                        }
                        if let Channel::Guest(i) = who {
                            g.dialogue.waiting[i] = 0.;
                            if turn.response.trim().is_empty() && !g.hunted() && !g.mood.fire {
                                // Let the player see movement immediately, even
                                // before the first token of a spoken reply.
                                g.say(format!("{}    {}", who.name(), g.people[i].activity), 1.8);
                            }
                        }
                    }
                }
                if !ok && !stale && !turn.used && !exhausted {
                    let repeated = turn.rejection.as_ref() == Some(&answer);
                    turn.rejection = Some(answer.clone());
                    g.record(&format!("Rejected {}", who.name()), &answer);
                    if who == Channel::Architect
                        && let Some(code) = msg["code"].as_str()
                    {
                        g.record(
                            "Unapplied rule",
                            &code
                                .chars()
                                .take(crate::data::RULE_BYTES)
                                .collect::<String>(),
                        );
                        if turn.drafts < MAX_DRAFTS {
                            if repeated {
                                answer.push_str(" The same problem remains. Try a different construction, simplify the affected parts or move the assembly.");
                            }
                            answer.push_str(&format!(
                                " Nothing changed. Repair the entire rule now. {} more attempt(s).",
                                MAX_DRAFTS - turn.drafts
                            ));
                        } else {
                            answer.push_str(" No changes made. Stop here.");
                        }
                    }
                }
                if ok
                    && let Some(previous) = prior
                    && previous != g.mood.environment
                {
                    answer.push_str(&g.mood.environment.receipt(
                        &previous,
                        g.hotel.seed,
                        g.hotel.footprint_site(),
                    ));
                }
                self.send(json!({"ok":ok,"result":answer}))?;
                continue;
            }
            // A prepared job's receipt and later result belong to the
            // simulation. Late narration must never claim it already fired.
            if !stale
                && turn.plan.is_none()
                && !(turn.used && who == Channel::Architect)
                && let Some(delta) = msg["delta"].as_str()
            {
                if !delta.is_empty() {
                    turn.first_ms
                        .get_or_insert_with(|| turn.sent.elapsed().as_millis() as u64);
                }
                if turn.response.len() + delta.len() <= 4096 {
                    turn.response.push_str(delta);
                }
                if !turn.auto {
                    if let Channel::Guest(i) = who {
                        // A stream can split a name across tokens. Keep protected
                        // dialogue private until the whole sentence is validated.
                        if g.frame.is_some() || g.sandbox {
                            g.spoken(i, &turn.response);
                        }
                    } else {
                        g.dialogue.streaming(who, &turn.response);
                    }
                }
            }
            if msg.get("done").is_some() {
                if let Channel::Guest(i) = who
                    && g.blocks_disclosure(i, &turn.response)
                {
                    turn.response = "I won’t put a name to it.".into();
                }
                if !stale {
                    let success = turn.used || !turn.response.trim().is_empty();
                    turn.report(g, who, self.model, if success { "ok" } else { "empty" });
                    if !turn.auto {
                        self.completed = Some(success);
                    }
                }
                if !stale && let Some(id) = turn.plan {
                    if !turn.used {
                        g.fail_job(
                            id,
                            turn.rejection
                                .as_deref()
                                .unwrap_or("The Architect couldn't prepare that change"),
                        );
                    }
                } else if !stale && !turn.auto {
                    if who == Channel::Architect
                        && !turn.used
                        && let Some(reason) = &turn.rejection
                    {
                        g.notice(Stage::Failed, reason);
                        g.listen(who, &turn.request, &format!("Couldn’t apply · {reason}"));
                    } else if who == Channel::Architect
                        && let Some(line) = &turn.receipt
                    {
                        // The receipt is the actual transaction result, even if
                        // the model appends a contradictory description.
                        confirm(g, who, &turn.request, line);
                    } else if !turn.response.trim().is_empty() {
                        if who == Channel::Architect && !turn.used {
                            let line = format!("No change · {}", turn.response);
                            g.notice(Stage::Unchanged, &turn.response);
                            g.listen(who, &turn.request, &line);
                        } else if matches!(who, Channel::Guest(_))
                            && g.frame.is_none()
                            && !g.sandbox
                        {
                            confirm(g, who, &turn.request, &turn.response);
                        } else {
                            g.listen(who, &turn.request, &turn.response);
                        }
                    } else if let Some(line) = &turn.receipt {
                        confirm(g, who, &turn.request, line);
                    } else if who == Channel::Architect {
                        let line = "The Architect finished without changing the dream.";
                        g.notice(Stage::Failed, line);
                        g.listen(who, &turn.request, line);
                    } else {
                        Company::local(g, who, &turn.request);
                    }
                } else if !turn.response.is_empty() && !stale {
                    g.record(&format!("Private · {}", who.name()), &turn.response);
                }
                // A delayed model can finish both its edit and reply in
                // one poll. Release elapsed orders before any later prompt,
                // including an explicit script that executes in this poll.
                if !stale && turn.used && turn.plan.is_some() && !self.queued.is_empty() {
                    g.run_queue();
                }
                self.turn = None;
                while let Some(entry) = self.queued.pop_front() {
                    if g.r.outcome != 0
                        || matches!(who, Channel::Guest(i) if !g.alive(i) || g.people[i].frozen())
                    {
                        self.queued.clear();
                        break;
                    }
                    if who == Channel::Architect
                        && Company::next_plan(g).is_some()
                        && g.queue.pending_before(entry.entered)
                    {
                        // A timer may have already elapsed while waiting
                        // for this model. Prepare its earlier order first.
                        self.queued.push_front(entry);
                        break;
                    }
                    if entry.context != RequestContext::current(g, who) {
                        continue;
                    }
                    if who == Channel::Architect
                        && let Some(aim) = &entry.aim
                        && let Err(error) = aim.validate(g)
                    {
                        Company::quick_reply(g, &entry.text, Err(error));
                        continue;
                    }
                    if who == Channel::Architect
                        && Company::control(&entry.text)
                        && Company::quick(g, &entry.text, entry.aim.as_ref())
                    {
                        continue;
                    }
                    if let Err(error) = self.begin_at(g, who, &entry.text, false, entry.aim.clone())
                    {
                        self.queued.push_front(entry);
                        return Err(error);
                    }
                    break;
                }
            }
        }
        Ok(())
    }
}
/// Some providers end a turn after an accepted action without a spoken
/// line. Acknowledge only what was committed. Never run the action twice.
fn receipt(g: &Game, who: Channel, action: &str, msg: &Value, answer: &str) -> String {
    let Channel::Guest(i) = who else {
        return answer.to_owned();
    };
    let target = msg["target"].as_str().unwrap_or("here");
    // Walking to a named guest remains legal. Do not turn that action
    // into an apparent identification in the spoken transcript.
    if matches!(action, "follow" | "visit" | "invite") && g.blocks_disclosure(i, target) {
        return "All right, give me a moment.".into();
    }
    match action {
        "follow" if target.eq_ignore_ascii_case("player") => "I’ll come with you.".into(),
        "follow" => format!("I’ll keep up with {target}."),
        "visit" if target.eq_ignore_ascii_case("player") => "I’m coming over.".into(),
        "visit" => format!("I’ll head over to {target}."),
        "invite" => format!("I’ve asked {target} to come over."),
        "inspect" => "I’ll take a look and come find you.".into(),
        "photograph" => "I’ll take the picture. Give me a moment to get there.".into(),
        "check_secret" => "I’ll only be a moment.".into(),
        "slip" => g.fragment(),
        "concede" => g.confession(),
        "confide" => g
            .confidence(i)
            .map(|c| g.dream.fill(&c.line))
            .unwrap_or_else(|| crate::journey::SCRIPT.memory.clone()),
        "dance" => "One dance, then.".into(),
        "avoid" => "I think I’ll give them some space.".into(),
        _ if g.mood.fire => "We’ve got to get out of here!".into(),
        _ => "Give me a moment.".into(),
    }
}
fn confirm(g: &mut Game, who: Channel, request: &str, line: &str) {
    if let Channel::Guest(i) = who
        && !g.hunted()
    {
        g.spoken(i, line);
    }
    g.listen(who, request, line);
}
fn perform(
    g: &mut Game,
    who: Channel,
    turn: &mut Turn,
    action: &str,
    msg: &Value,
) -> Result<String> {
    let value = |key: &str| msg[key].as_str().unwrap_or_default();
    match who {
        Channel::Guest(i) => {
            ensure!(
                !g.blocks_disclosure(i, value("activity")),
                "Keep names out of activity descriptions while protecting a secret."
            );
            ensure!(
                g.decide(i, action, value("target"), value("activity"), !turn.auto),
                "Cannot {action} {} now. Follow requires a person. Use player for the speaker, or visit to go somewhere alone.",
                value("target")
            );
            if !turn.auto || turn.observing.is_some() {
                g.assess(i, msg["suspicion"].as_u64().unwrap_or(0) as usize);
            }
            if turn.observing.is_some() && turn.observing == g.people[i].observation {
                g.people[i].observation = None;
            }
            if matches!(action, "slip" | "concede") {
                return Ok(receipt(g, who, action, msg, ""));
            }
            if action == "confide"
                && let Some(c) = g.confidence(i)
            {
                return Ok(format!(
                    "Your defenses have collapsed. Share this in your own words now. {}",
                    g.dream.fill(&c.line)
                ));
            }
            if action == "inspect" {
                return Ok("You agreed to go, inspect it and report back. You haven't seen it yet. Tell the visitor you'll come find them.".into());
            }
            Ok("Action accepted.".into())
        }
        Channel::Architect => {
            ensure!(action == "rewrite", "Expected an Architect rule");
            let code = value("code");
            let weight = msg["weight"].as_u64().unwrap_or(1) as usize;
            if let Some(id) = turn.plan {
                g.prepare_job(id, code, weight)
            } else {
                let (line, scheduled) =
                    g.execute_aimed_rule(code, weight, Some(&turn.request), turn.aim.as_ref())?;
                // A tool may choose a deferred action without a matching
                // phrase in the request. Its result belongs to the queue too.
                if let Some(id) = scheduled {
                    turn.plan = Some(id);
                    g.listen(who, &turn.request, &line);
                }
                Ok(line)
            }
        }
    }
}
const WARM_LIMIT: usize = 5;
pub struct Company {
    #[cfg(test)]
    reconnect: Option<Session>,
    models: Models,
    local_roles: [bool; 2],
    offline: bool,
    sessions: BTreeMap<(i32, Channel), Session>,
}
impl Company {
    pub fn new(_res: &Resources, offline: bool) -> Self {
        Self {
            #[cfg(test)]
            reconnect: None,
            models: Models::default(),
            local_roles: [offline; 2],
            offline,
            sessions: BTreeMap::new(),
        }
    }
    pub fn with_models(mut self, models: Models) -> Self {
        self.models = models;
        self
    }
    pub fn label(&self) -> String {
        if self.offline {
            return "Local dialogue and dream rules".into();
        }
        let role = |who| {
            let name = format!("{:?}", self.models.for_channel(who));
            if self.local_roles[usize::from(who != Channel::Architect)] {
                format!("{name} (local fallback)")
            } else {
                name
            }
        };
        format!(
            "Architect   {}    ·    Guests   {}",
            role(Channel::Architect),
            role(Channel::Guest(0))
        )
    }
    /// Build a view from real work for this visit. A timed turn contains
    /// internal instructions. Fold it into the matching player order instead.
    pub fn construction<'a>(&'a self, g: &'a Game) -> Vec<Work<'a>> {
        let who = Channel::Architect;
        let session = self.sessions.get(&(g.scene_id(), who));
        let active = session
            .and_then(|s| s.turn.as_ref())
            .filter(|t| !t.used && !t.stale(g, who));
        let mut rows = Vec::new();
        let plan = active.and_then(|t| t.plan);
        if let Some(turn) = active {
            let mut row = match turn.plan {
                Some(id) => g
                    .queue
                    .work(g.step_no)
                    .find(|j| j.ticket == Some(Ticket::Order(id)))
                    .expect("a live plan belongs to an existing order"),
                None => {
                    let mut row = Work::new(Stage::Shaping, &turn.request);
                    row.ticket = Some(Ticket::Live(turn.sent));
                    row
                }
            };
            row.stage = if turn.rejection.is_some() {
                Stage::Retrying
            } else {
                Stage::Shaping
            };
            row.since = turn.started;
            rows.push(row);
        }
        rows.extend(g.results());
        if let Some(session) = session {
            let visit = RequestContext::current(g, who);
            rows.extend(
                session
                    .queued
                    .iter()
                    .filter(|r| r.context == visit)
                    .map(|r| {
                        let mut row = Work::new(Stage::Pending, &r.text);
                        row.ticket = Some(Ticket::Pending(r.entered));
                        row
                    }),
            );
        }
        rows.extend(
            g.queue
                .work(g.step_no)
                .filter(|row| row.ticket != plan.map(Ticket::Order)),
        );
        rows
    }

    pub fn stop(&mut self) {
        self.local_roles = [self.offline; 2];
        self.sessions.clear();
    }
    fn local(g: &mut Game, who: Channel, text: &str) {
        match who {
            Channel::Guest(i) => {
                let reply = g.local_reply(i, text);
                g.spoken(i, &reply);
                g.listen(who, text, &reply);
            }
            Channel::Architect => {
                let line = if g.set.memory.is_some() {
                    "Offline. Try “make it snow”, “slow down time” or “gravity 20%” in this dream."
                } else if g.set.room().is_some() {
                    "Offline. Try “set the timer”, “delay the train” or “turn on the lamp” in the matching room."
                } else {
                    "Offline. Try “first dance”, “make it snow”, “gravity 20%” or “open garage”."
                };
                g.listen(who, text, line);
                g.notice(Stage::Failed, line);
            }
        }
    }
    // Opening Tab starts the isolated process and its thread, never a paid
    // turn. First-use recall still goes out with the player's first words.
    pub fn prewarm_architect(&mut self, g: &Game) {
        if !self.offline && g.started && g.r.outcome == 0 {
            let _ = self.session(g, Channel::Architect, false);
        }
    }
    // These are explicit editor controls, not natural-language dream requests.
    fn control(text: &str) -> bool {
        let text = text.trim();
        text.starts_with("js:")
            || crate::history::command(text.to_ascii_lowercase().trim_end_matches(['!', '.', ',']))
                .is_some()
    }
    pub fn open_study(&mut self, g: &mut Game, request: &str) {
        if g.r.outcome != 0 {
            return;
        }
        g.record("Dream Book", request);
        let result = g
            .quick_effect(request)
            .unwrap_or_else(|| Err(anyhow::anyhow!("This study isn't available here.")));
        Self::quick_reply(g, request, result);
    }
    fn fallback(g: &mut Game, text: &str, aim: Option<&Aim>, why: &str) {
        let result = if let Some(aim) = aim
            && let Err(error) = aim.validate(g)
        {
            Err(error)
        } else if let Some(action) = g.quick_effect_from(text, aim) {
            action
        } else {
            let failure = format!("{why} No local rule fits this request.");
            g.notice(Stage::Failed, &failure);
            g.listen(Channel::Architect, text, &failure);
            return;
        };
        let reply = match result {
            Ok(line) => format!("Local fallback · {line}"),
            Err(error) => format!("Local fallback failed · {error}"),
        };
        g.record("Local fallback", why);
        g.notice(Stage::Reply, &reply);
        g.listen(Channel::Architect, text, &reply);
    }
    fn quick(g: &mut Game, text: &str, aim: Option<&Aim>) -> bool {
        if let Some(aim) = aim
            && let Err(error) = aim.validate(g)
        {
            Self::quick_reply(g, text, Err(error));
            return true;
        }
        let Some(result) = g.quick_effect_from(text, aim) else {
            return false;
        };
        Self::quick_reply(g, text, result);
        true
    }
    fn quick_reply(g: &mut Game, text: &str, result: Result<String>) {
        let reply = result.unwrap_or_else(|e| {
            let line = e.to_string();
            g.notice(Stage::Failed, &line);
            line
        });
        g.listen(Channel::Architect, text, &reply);
    }
    /// Keep a small warm pool across the dream stack. Prefer replacing
    /// idle sessions outside this room. Never interrupt a player's turn
    /// to make room for background reasoning.
    fn reserve(&mut self, active_depth: i32, auto: bool) -> bool {
        if self.sessions.len() < WARM_LIMIT {
            return true;
        }
        let victim = self
            .sessions
            .iter()
            .filter(|(_, s)| {
                s.turn.is_none()
                    || (!auto && s.turn.as_ref().is_some_and(|t| t.auto) && s.queued.is_empty())
            })
            .min_by_key(|((depth, who), session)| {
                (
                    session.turn.is_some(),
                    *depth == active_depth,
                    *who == Channel::Architect,
                    session.last_used,
                )
            })
            .map(|(&key, _)| key);
        if let Some(key) = victim {
            self.sessions.remove(&key);
            return true;
        }
        false
    }
    pub fn ask(&mut self, g: &mut Game, who: Channel, text: &str, auto: bool) {
        if g.r.outcome != 0
            || matches!(who, Channel::Guest(i) if !g.alive(i) || g.people[i].frozen())
        {
            return;
        }
        let key = (g.scene_id(), who);
        if self
            .sessions
            .get(&key)
            .and_then(|s| s.turn.as_ref())
            .is_some_and(|t| t.context != RequestContext::current(g, who))
        {
            self.sessions.remove(&key);
        }
        if !auto {
            g.record(&format!("You → {}", who.name()), text);
            if let Some(line) = g.seed_request(who, text) {
                confirm(g, who, text, &line);
                return;
            }
            // Drop the backlog before cancelling a preparation. Cancelling
            // just one scheduled order would otherwise replay the rest.
            if who == Channel::Architect && crate::queue::clears_queue(text) {
                let count = self.sessions.get_mut(&key).map_or(0, |s| {
                    let n = s.queued.len();
                    s.queued.clear();
                    n
                });
                let reply = g.clear_queue(count);
                g.listen(who, text, &reply);
                self.retire_cancelled_plan(g);
                return;
            }
            // Capture the clock and event while the user is asking, even
            // if the live provider is still answering an earlier request.
            if who == Channel::Architect
                && let Some(reply) = g.queue_request(text, self.offline)
            {
                Self::quick_reply(g, text, reply);
                self.prepare_next(g);
                return;
            }
            if let Channel::Guest(i) = who
                && let Some(reply) = g.greeting(i, text)
                && self
                    .sessions
                    .get(&(g.scene_id(), who))
                    .is_none_or(|s| s.turn.as_ref().is_none_or(|t| t.auto))
            {
                g.people[i].epoch += 1;
                g.spoken(i, reply);
                g.listen(who, text, reply);
                return;
            }
            // A speculative thought must not sit in front of a real
            // conversation. Reconnect with this guest's bounded recall.
            if self
                .sessions
                .get(&key)
                .and_then(|s| s.turn.as_ref())
                .is_some_and(|t| t.auto)
            {
                self.sessions.remove(&key);
            }
            // Preserve order when a slower compound edit is still in flight.
            if who == Channel::Architect
                && (self.offline || Self::control(text))
                && self
                    .sessions
                    .get(&(g.scene_id(), who))
                    .is_none_or(|s| s.turn.as_ref().is_none_or(|t| t.used) && s.queued.is_empty())
                && let Some(result) = g.quick_effect(text)
            {
                // The previous tool already changed the world. Preserve its
                // receipt in order, then drain its remaining narration silently.
                if let Some(session) = self.sessions.get_mut(&key)
                    && let Some(t) = &mut session.turn
                    && !t.retired
                {
                    if t.plan.is_none()
                        && let Some(line) = &t.receipt
                    {
                        g.listen(who, &t.request, line);
                    }
                    t.report(g, who, session.model, "ok");
                    t.retired = true;
                }
                Self::quick_reply(g, text, result);
                return;
            }
        }
        self.dispatch(g, who, text, auto, None);
    }
    fn dispatch(&mut self, g: &mut Game, who: Channel, text: &str, auto: bool, aim: Option<Aim>) {
        let key = (g.scene_id(), who);
        if self.offline {
            if !auto {
                self.local_roles[usize::from(who != Channel::Architect)] = true;
                Self::local(g, who, text);
            }
            return;
        }
        if !auto && who != Channel::Architect {
            g.say(format!("{}   …", who.name()), 10.);
        }
        if self
            .session(g, who, auto)
            .and_then(|session| {
                if aim.is_some() {
                    session.begin_at(g, who, text, auto, aim.clone())
                } else {
                    session.begin(g, who, text, auto)
                }
            })
            .is_err()
        {
            self.sessions.remove(&key);
            if !auto {
                self.local_roles[usize::from(who != Channel::Architect)] = true;
                if who == Channel::Architect {
                    Self::fallback(g, text, aim.as_ref(), "Architect unavailable.");
                } else {
                    Self::local(g, who, text);
                }
            }
        }
    }
    fn retire_cancelled_plan(&mut self, g: &mut Game) {
        let who = Channel::Architect;
        let key = (g.scene_id(), who);
        let abandoned = self
            .sessions
            .get(&key)
            .and_then(|s| s.turn.as_ref())
            .is_some_and(|t| t.plan.is_some_and(|id| !g.queue.contains(id)));
        if abandoned {
            self.interrupt_architect(g);
        }
    }
    pub fn cancel(&mut self, g: &mut Game, ticket: Ticket) {
        let who = Channel::Architect;
        if let Ticket::Order(id) = ticket {
            if g.queue.contains(id) {
                self.ask(g, who, &format!("cancel {id}"), false);
            }
            return;
        }
        let Some(s) = self.sessions.get_mut(&(g.scene_id(), who)) else {
            return;
        };
        let text =
            match ticket {
                Ticket::Live(sent) => {
                    let Some(turn) = s.turn.as_ref().filter(|t| {
                        t.sent == sent && !t.used && !t.stale(g, who) && t.plan.is_none()
                    }) else {
                        return;
                    };
                    turn.request.clone()
                }
                Ticket::Pending(entered) => {
                    let Some(i) = s.queued.iter().position(|r| {
                        r.entered == entered && r.context == RequestContext::current(g, who)
                    }) else {
                        return;
                    };
                    s.queued.remove(i).unwrap().text
                }
                Ticket::Order(_) => unreachable!(),
            };
        let line = format!("Cancelled “{}”.", crate::dialogue::brief(&text, 72));
        g.record("Queue", &line);
        g.dialogue.streaming(who, &line);
        g.notice(Stage::Cancelled, &text);
        if matches!(ticket, Ticket::Live(_)) {
            self.interrupt_architect(g);
            self.prepare_next(g);
        }
    }
    fn interrupt_architect(&mut self, g: &mut Game) {
        let who = Channel::Architect;
        let key = (g.scene_id(), who);
        // The provider has one turn in flight per pipe. Close this pipe to
        // interrupt it. Resubmit unrelated player input exactly once.
        let mut session = self.sessions.remove(&key).unwrap();
        if let Some(turn) = session.turn.take() {
            turn.report(
                g,
                who,
                session.model,
                if turn.used { "prepared" } else { "cancelled" },
            );
        }
        let pending = std::mem::take(&mut session.queued);
        drop(session);
        let context = RequestContext::current(g, who);
        for entry in pending {
            if g.r.outcome != 0 || entry.context != context {
                continue;
            }
            // Reconnect in submission order. Preserve the original ticket
            // and its ordering against timers which are still preparing.
            if g.queue.pending_before(entry.entered) {
                self.prepare_next(g);
            }
            if let Some(s) = self.sessions.get_mut(&key)
                && s.turn.is_some()
            {
                s.queued.push_back(entry);
                continue;
            }
            if let Some(aim) = &entry.aim
                && let Err(reason) = aim.validate(g)
            {
                Self::quick_reply(g, &entry.text, Err(reason));
                continue;
            }
            if Self::control(&entry.text) && Self::quick(g, &entry.text, entry.aim.as_ref()) {
                continue;
            }
            self.dispatch(g, who, &entry.text, false, entry.aim);
        }
    }
    fn next_plan(g: &mut Game) -> Option<(u32, String, Option<Aim>)> {
        loop {
            let next = g.queue.unprepared()?;
            if let Some(pointing) = &next.2
                && let Err(error) = pointing.validate(g)
            {
                g.fail_job(next.0, &error.to_string());
                continue;
            }
            return Some(next);
        }
    }
    fn prepare_next(&mut self, g: &mut Game) {
        self.retire_cancelled_plan(g);
        let who = Channel::Architect;
        let key = (g.scene_id(), who);
        if g.r.outcome != 0 || self.offline {
            return;
        }
        // Reject any stale pointer before waiting for the worker. These
        // orders have no valid target, even if another turn is streaming.
        let Some((id, action, aim)) = Self::next_plan(g) else {
            return;
        };
        if self.sessions.get(&key).is_some_and(|s| s.turn.is_some()) {
            return;
        }
        let original = g.queue.original(id).unwrap_or(&action);
        let prompt = format!(
            "Original request: {original}\nThe simulation already owns the timing of queued action #{id}. Prepare ONLY the following change with rewrite_world NOW. It will run later at the trigger. Do not call a scheduling helper, announce the effect, or repeat the performance. Action: {action}"
        );
        let result = self.session(g, who, false).and_then(|session| {
            session.begin_at(g, who, &prompt, false, aim)?;
            session.turn.as_mut().unwrap().plan = Some(id);
            Ok(())
        });
        if result.is_err() {
            self.sessions.remove(&key);
            self.local_roles[0] = true;
            g.fallback_job(id, "Architect unavailable");
        }
    }
    fn session(&mut self, g: &Game, who: Channel, auto: bool) -> Result<&mut Session> {
        let key = (g.scene_id(), who);
        if !self.sessions.contains_key(&key) {
            // The private Architect has one dedicated slot. A full
            // cast of answering guests is not a provider outage.
            ensure!(
                self.reserve(key.0, auto)
                    || (who == Channel::Architect && self.sessions.len() == WARM_LIMIT),
                "All voices are busy"
            );
            let connect = || Session::connect(who, g, self.models.for_channel(who));
            #[cfg(test)]
            let session = self.reconnect.take().map_or_else(connect, Ok)?;
            #[cfg(not(test))]
            let session = connect()?;
            self.sessions.insert(key, session);
        }
        Ok(self.sessions.get_mut(&key).unwrap())
    }
    pub fn poll(&mut self, g: &mut Game) {
        self.sessions.retain(|&(depth, who), s| {
            if depth == g.scene_id() {
                if matches!(who, Channel::Guest(i) if !g.alive(i) || g.people[i].frozen()) {
                    if let Channel::Guest(i) = who {
                        g.dialogue.waiting[i] = 0.;
                    }
                    if let Some(t) = s.turn.as_ref() {
                        t.report(g, who, s.model, "superseded");
                    }
                    return false;
                }
                let Some(t) = s.turn.as_ref() else {
                    return true;
                };
                if t.context == RequestContext::current(g, who) {
                    return true;
                }
                if let Channel::Guest(i) = who {
                    g.dialogue.waiting[i] = 0.;
                }
                t.report(g, who, s.model, "superseded");
                return false;
            }
            // No suspended layer can receive a reply or run a tool.
            s.turn.is_none()
                && s.last_used
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(75))
        });
        for i in std::mem::take(&mut g.requests) {
            self.ask(g, Channel::Guest(i), "", true);
        }
        self.sessions.retain(|&(depth, who), session| {
            let slot = usize::from(who != Channel::Architect);
            let Err(error) = session.receive(g, who) else {
                if let Some(ok) = session.completed.take() {
                    self.local_roles[slot] = !ok;
                }
                return true;
            };
            if let Some(turn) = &session.turn
                && !turn.stale(g, who)
            {
                turn.report(g, who, session.model, &error.to_string());
                if !turn.auto {
                    self.local_roles[slot] = true;
                }
            }
            if depth != g.scene_id() || g.r.outcome != 0 {
                return false;
            }
            let failure = if error.to_string() == "Timed out" {
                "The Architect timed out. No change was made."
            } else {
                "The Architect disconnected before the change."
            };
            let current = session
                .turn
                .take()
                .filter(|t| !t.stale(g, who) && !t.auto)
                .and_then(|t| {
                    if let Some(id) = t.plan {
                        if !t.used {
                            if t.rejection.is_none() {
                                g.fallback_job(id, failure);
                            } else {
                                g.fail_job(id, failure);
                            }
                        }
                        None
                    } else if let Some(line) = &t.receipt {
                        confirm(g, who, &t.request, line);
                        None
                    } else if who == Channel::Architect && t.rejection.is_none() {
                        Self::fallback(g, &t.request, t.aim.as_ref(), failure);
                        None
                    } else if who == Channel::Architect {
                        g.notice(Stage::Failed, failure);
                        g.listen(who, &t.request, failure);
                        None
                    } else if matches!(who, Channel::Guest(_)) && g.frame.is_none() && !g.sandbox {
                        // A dropped stream is never a complete, validated answer.
                        Some((t.request, t.aim))
                    } else if !t.response.trim().is_empty() {
                        g.listen(who, &t.request, &t.response);
                        None
                    } else {
                        Some((t.request, t.aim))
                    }
                });
            let context = RequestContext::current(g, who);
            let guest_blocked =
                matches!(who, Channel::Guest(i) if !g.alive(i) || g.people[i].frozen());
            let pending = session.queued.drain(..).filter_map(|r| {
                (r.context == context && !guest_blocked).then_some((r.text, r.aim))
            });
            for (text, aim) in current.into_iter().chain(pending) {
                self.local_roles[slot] = true;
                if who == Channel::Architect {
                    Self::fallback(g, &text, aim.as_ref(), failure);
                    continue;
                }
                g.record(who.name(), "Session unavailable, using local responses.");
                Self::local(g, who, &text);
            }
            false
        });
        self.prepare_next(g);
        let who = Channel::Architect;
        let active = self
            .sessions
            .get(&(g.scene_id(), who))
            .and_then(|s| s.turn.as_ref())
            .is_some_and(|t| !t.used && !t.stale(g, who) && t.plan.is_none());
        g.construction.flux.pending(active, g.ui_tick());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_spoilers_and_premature_actions_never_reach_speech_or_history() {
        for disconnect in [false, true] {
            let mut g = Game::new(1737324).unwrap();
            g.start();
            crate::proof::face_guest(&mut g, 0).unwrap();
            let who = Channel::Guest(0);
            let name = crate::data::NAMES[g.dream.answer];
            let mut c = Company::new(&Resources::locate().unwrap(), false);
            let (session, sent, reply) = pipe();
            c.sessions.insert((0, who), session);
            c.ask(&mut g, who, "Who are you leaving with?", false);
            let prompt = sent.try_recv().unwrap()["text"]
                .as_str()
                .unwrap()
                .to_owned();
            assert!(prompt.contains("Guarded") && !prompt.contains(&g.confession()));
            for (action, activity) in [
                ("concede", "Speaking"),
                ("confide", "Whispering"),
                ("slip", "Glancing away"),
                ("stay", name),
            ] {
                reply
                    .send(json!({"action":action, "target":"player","activity":activity}))
                    .unwrap();
                c.poll(&mut g);
                assert_eq!(sent.try_recv().unwrap()["ok"], false);
                assert!(!g.people[0].activity.contains(name));
            }
            for delta in [&name[..2], &name[2..]] {
                reply.send(json!({"delta":delta})).unwrap();
                c.poll(&mut g);
                assert!(!g.speech.contains(name));
                assert!(!g.dialogue.context(who).contains(name));
            }
            if !disconnect {
                reply.send(json!({"done":true})).unwrap();
            }
            drop(reply);
            c.poll(&mut g);
            assert!(!g.opened.contains("confidence"));
            assert!(!g.speech.contains(name));
            assert_eq!(g.dialogue.history.len(), 1);
            assert!(!g.dialogue.history[0].said.contains(name));
        }
    }

    #[test]
    fn live_turns_see_updated_permissions_in_the_same_session() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        crate::proof::face_guest(&mut g, 0).unwrap();
        let (mut s, sent, reply) = pipe();
        let who = Channel::Guest(0);
        for (room, stance, action) in [
            ("garden", "Rattled", "check_secret"),
            ("kitchen", "Cornered", "slip"),
            ("suites", "collapsed", "concede"),
        ] {
            assert!(g.inspect(room));
            s.begin(&mut g, who, &format!("Explain the {room}"), false)
                .unwrap();
            let prompt = sent.try_recv().unwrap()["text"]
                .as_str()
                .unwrap()
                .to_owned();
            assert!(prompt.contains(stance));
            assert_eq!(prompt.contains(&g.confession()), action == "concede");
            let target = if action == "check_secret" {
                "here"
            } else {
                "player"
            };
            reply
                .send(json!({"action":action,"target":target,"activity":"Nervous"}))
                .unwrap();
            reply.send(json!({"done":true})).unwrap();
            s.receive(&mut g, who).unwrap();
            let receipt = sent.try_recv().unwrap();
            assert_eq!(receipt["ok"], true, "{receipt}");
            assert_eq!(
                g.dialogue
                    .context(who)
                    .contains(crate::data::NAMES[g.dream.answer]),
                action == "concede"
            );
        }
    }

    #[test]
    fn asking_again_during_stale_turn_preserves_fresh_visit() {
        let (input, written) = mpsc::sync_channel(24);
        let (respond, output) = mpsc::channel();
        let who = Channel::Guest(2);
        let mut s = Session {
            model: backend::Model::Terra,
            completed: None,
            _guard: None,
            input,
            output,
            turn: None,
            last_used: None,
            queued: VecDeque::new(),
        };
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        s.begin(&mut g, who, "first", false).unwrap();
        s.begin(&mut g, who, "cancelled", false).unwrap();
        g.camera.p = g.people[0].pos + glam::vec2(0., 1.7);
        g.enter_dream().unwrap();
        g.wake().unwrap();
        s.begin(&mut g, who, "second", false).unwrap();
        s.begin(&mut g, who, "third", false).unwrap();
        for msg in [
            json!({"delta":"from another visit"}),
            json!({"done":true}),
            json!({"done":true}),
        ] {
            respond.send(msg).unwrap();
        }
        s.receive(&mut g, who).unwrap();
        assert!(!g.speech.contains("another visit"));
        for expected in ["first", "second", "third"] {
            assert!(
                written.try_recv().unwrap()["text"]
                    .as_str()
                    .unwrap()
                    .contains(expected)
            );
        }
        assert!(written.try_recv().is_err());
        assert_eq!(s.turn.as_ref().unwrap().request, "third");
    }
    #[test]
    fn offline_witnesses_and_private_information() {
        for (index, topic) in ["Which bags?", "How many prints?", "What made the sound?"]
            .iter()
            .enumerate()
        {
            let mut g = Game::new(1737324 + index as u32).unwrap();
            let name = crate::data::NAMES[g.dream.answer];
            let reply = g.local_reply(g.dream.witness, topic);
            assert!(
                !reply.contains(name),
                "surface witness leaked {name}: {reply}"
            );
            assert!(
                reply.contains("garage") || reply.contains("strongbox"),
                "surface witness should point to dream-gated lead: {reply}"
            );
            assert!(!g.local_reply(0, topic).contains(name));
            assert!(
                !g.prompt_for(Channel::Architect, "hello", false)
                    .contains(&g.dream.fill(&g.dream.mission().secret))
            );
        }
    }
}

/// Opt in explicitly. This sends a tiny synthetic playthrough to the locally
/// signed-in provider and exercises the real game, sessions and validated tools.
#[cfg(test)]
mod live {
    use super::*;
    use crate::{
        data::{NAMES, bearing},
        journal::Journal,
    };
    use glam::vec2;
    fn turn(c: &mut Company, g: &mut Game, who: Channel, text: &str) {
        let start = Instant::now();
        let key = (g.scene_id(), who);
        c.ask(g, who, text, false);
        if who == Channel::Architect && c.sessions.get(&key).is_some_and(|s| s.turn.is_some()) {
            assert_eq!(c.construction(g)[0].stage, Stage::Shaping);
        }
        if who == Channel::Architect
            && !c.sessions.contains_key(&key)
            && text.starts_with("Delay the train")
        {
            println!("Local train and gravity edit · {:?}", start.elapsed());
            return;
        }
        let mut first = None;
        let mut last = Instant::now();
        loop {
            let now = Instant::now();
            g.advance(now.duration_since(last).as_secs_f64());
            last = now;
            c.poll(g);
            let s = c
                .sessions
                .get(&key)
                .expect("Real bridge did not run or provider disconnected");
            if s.turn.is_none() {
                break;
            }
            if first.is_none() && s.turn.as_ref().is_some_and(|t| !t.response.is_empty()) {
                first = Some(start.elapsed());
            }
            assert!(start.elapsed() < Duration::from_secs(55));
            thread::sleep(Duration::from_millis(10));
        }
        println!(
            "{:?} {} · first {:?} · total {:?} · {}",
            g.set.depth,
            who.name(),
            first,
            start.elapsed(),
            if who == Channel::Architect {
                g.dialogue.context(who)
            } else {
                &g.speech
            }
        );
    }
    fn next(g: &mut Game, id: usize) {
        let offset = vec2(0., 2.2);
        g.camera.p = g.people[id].pos + offset;
        g.camera.yaw = bearing(offset);
        g.enter_dream().unwrap()
    }
    /// No kit name, geometry hint, tool name or code is supplied in the
    /// player turn. Require a new articulated mesh and a moving trajectory.
    #[test]
    #[ignore = "live Architect, unseen subject from a player description"]
    fn architect_builds_an_unlisted_creature_in_motion() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Dream up an enormous deep sea jellyfish made of stained rose glass with fine brass ribs and trailing, luminous tendrils. Make it breathe and drift back and forth down the middle of this aisle above our heads.",
        );
        let before = g.fleet.summary();
        eprintln!("Live assembly {before}");
        assert!(
            g.fleet.has_articulated_design(),
            "Expected a new assembly with moving parts, got {}",
            g.latest
        );
        for _ in 0..90 {
            g.tick();
        }
        assert_ne!(g.fleet.summary()[0]["position"], before[0]["position"]);
    }
    #[test]
    #[ignore = "live Architect, new articulated subject with no gallery recipe"]
    fn architect_shapes_an_unlisted_flying_instrument() {
        let mut game = Game::new(613998).unwrap();
        game.start();
        let mut company = Company::new(&Resources::locate().unwrap(), false);
        turn(
            &mut company,
            &mut game,
            Channel::Architect,
            "Have a huge flying mandolin drift back and forth above this aisle. Give it an amber pear-shaped body, a long dark neck, real golden strings, and two translucent dragonfly wings beating on hinges.",
        );
        let before = game.fleet.summary();
        eprintln!("Live assembly {before}");
        assert!(
            game.fleet.has_articulated_design(),
            "No new articulated object. {}",
            game.latest
        );
        for _ in 0..120 {
            game.tick();
        }
        assert_ne!(game.fleet.summary()[0]["position"], before[0]["position"]);
    }

    #[test]
    #[ignore = "live Architect, unlisted clockwork sea animal"]
    fn architect_designs_a_second_unlisted_machine() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Dream me an enormous clockwork nautilus swimming slowly back and forth above this aisle, with a pearl shell coiled into a spiral, a pair of exposed golden gears turning in opposite directions and fans of deep blue fins opening and closing.",
        );
        let before = g.fleet.summary();
        eprintln!("Live assembly {before}");
        assert!(
            g.fleet.has_articulated_design(),
            "Expected a new articulated assembly, got {}",
            g.latest
        );
        for _ in 0..120 {
            g.tick();
        }
        assert_ne!(g.fleet.summary()[0]["position"], before[0]["position"]);
    }
    #[test]
    #[ignore = "live Architect, synthetic request"]
    fn architect_can_float_parked_cars_and_revert() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.camera.p = vec2(-6., 10.);
        g.camera.yaw = std::f32::consts::PI;
        g.camera.pitch = -0.27;
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let point = vec2(-6., 13.5);
        assert!(!g.nav.player(point, 0.));
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Levitate all the parked cars in this garage two and a half metres off the ground so I can walk underneath them. Leave everything else alone.",
        );
        assert!(
            g.hotel
                .fixtures
                .all
                .iter()
                .filter(|f| f.kind == "car")
                .all(|f| f.pos.y >= 2. && !f.hidden())
        );
        assert!(g.nav.player(point, 0.));
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Bring the cars back down to the floor.",
        );
        assert!(!g.nav.player(point, 0.));
    }
    #[test]
    #[ignore = "live Architect, synthetic request"]
    fn architect_can_invert_the_existing_town() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.camera.p = vec2(1., -16.57);
        g.camera.yaw = 0.;
        g.camera.pitch = 0.;
        let initial = g.mood.clone();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Turn all the existing buildings outside upside down and have them float, gently bobbing high in the air. Leave the water, trees and this hotel alone.",
        );
        let l = &g.mood.environment.landscape;
        assert_eq!(l.forest, initial.environment.landscape.forest);
        assert_eq!(l.water, initial.environment.landscape.water);
        assert!(l.districts.iter().any(|s| {
            s.target == "building"
                && s.area.is_none()
                && s.patch.bob.is_some_and(|n| n > 0.)
                && s.patch.lift.is_some_and(|n| n > 1.)
                && [s.patch.roll, s.patch.pitch]
                    .into_iter()
                    .flatten()
                    .any(|deg| (deg.abs() - 180.).abs() < 1.)
        }));
        assert_eq!(g.mood.props, initial.props);
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Restore the town exactly as it was.",
        );
        assert_eq!(g.mood.environment, initial.environment);
    }
    #[test]
    #[ignore = "live Architect, synthetic request"]
    fn architect_can_invent_a_skyline() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.camera.p = vec2(5.49, -16.57);
        g.camera.yaw = 0.;
        let initial = g.mood.clone();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Across the river, make a colossal golden gyroscope that spins in mid-air. Put two smaller copies next to it, also spinning. Clear the town so we can see them.",
        );
        let land = &g.mood.environment.landscape;
        assert_eq!(land.town, 0.);
        let spinning = land
            .landmarks
            .iter()
            .flat_map(|l| &l.placements)
            .filter(|a| a.spin != 0. && a.lift > 0.)
            .count();
        assert_eq!(spinning, 3);
        assert_eq!(g.mood.props, initial.props);
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Remove the three gyroscopes but keep the town gone.",
        );
        assert!(g.mood.environment.landscape.landmarks.is_empty());
        assert_eq!(g.mood.environment.landscape.town, 0.);
    }
    #[test]
    #[ignore = "live Architect, synthetic request"]
    fn architect_can_reshape_a_landscape_and_restore_it() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.camera.p = vec2(5.49, -16.57);
        g.camera.yaw = 0.;
        let initial = g.mood.clone();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Erase the whole town outside. Raise a steep island in front of me across the river. Hang a huge ringed violet planet over it and turn on the northern lights. Do it together now.",
        );
        let env = &g.mood.environment;
        assert_eq!(env.landscape.town, 0.);
        assert!(env.landscape.brushes.iter().any(|b| b.rise > 0.));
        assert!(env.sky.bodies.iter().any(|p| p.rings));
        assert!(env.sky.aurora > 0.);
        assert_eq!(g.mood.props, initial.props);
        println!("Applied landscape {}", serde_json::to_string(env).unwrap());
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Restore this visit's original terrain, town and sky exactly.",
        );
        assert_eq!(g.mood.environment, initial.environment);
    }
    #[test]
    #[ignore = "live Architect, synthetic request"]
    fn architect_can_sabotage_and_repair_film_without_deleting_a_prop() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let equipment = g.mood.props.clone();
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Sabotage the roll inside the photographer’s rangefinder. I want her next exposure to fail, but leave her and the guests in place.",
        );
        assert_eq!(g.set.film, crate::photograph::Film::Jammed);
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Slip an undamaged roll into that same rangefinder so it works again.",
        );
        assert_eq!(g.set.film, crate::photograph::Film::Ready);
        assert_eq!(g.mood.props, equipment);
    }
    #[test]
    #[ignore = "live Architect, synthetic request"]
    fn architect_prepares_a_future_rule() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "After the group photo, give the ballroom precisely thirty-seven percent of normal gravity, so petals drift slowly.",
        );
        assert!(g.queue.unprepared().is_none() && g.queue.ids() == [1]);
        assert_eq!(c.construction(&g)[0].stage, Stage::Waiting);
        assert_eq!(g.mood.gravity, 1.);
        for _ in 0..(g.dream.program().at("portrait") as usize + 40) * 60 {
            if g.queue.is_empty() {
                break;
            }
            g.tick();
        }
        assert!(
            g.queue.is_empty() && (g.mood.gravity - 0.37).abs() < 0.001,
            "{}",
            g.speech
        );
        let view = c.construction(&g);
        assert_eq!(view[0].stage, Stage::Applied);
        println!("Applied at {:.2}s · {}", g.time(), view[0].action);
    }
    #[test]
    #[ignore = "live guest, synthetic request"]
    fn visit_and_report() {
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let id = 5;
        let pos = g.people[id].pos;
        g.camera.p = (0..24)
            .map(|n| pos + crate::data::heading(n as f32 * 0.261799) * 1.59)
            .find(|&p| {
                g.nav.player(p, 0.)
                    && g.nav
                        .line(crate::data::xz(p, 1.63), crate::data::xz(pos, 1.56))
            })
            .unwrap();
        g.camera.yaw = bearing(g.camera.p - pos);
        assert!(g.can_talk(id));
        turn(
            &mut c,
            &mut g,
            Channel::Guest(id),
            "Leon, will you please check the tags on the bags in the garage, then come back and tell me what you saw?",
        );
        assert!(g.people[id].errand.is_some());
        assert!(g.notes.is_empty());
        g.camera = crate::stage::Camera::default();
        for _ in 0..4500 {
            if g.people[id].errand.is_none() {
                break;
            }
            g.tick();
        }
        assert!(
            g.opened.contains("garage"),
            "{} at {}",
            g.people[id].activity,
            g.time()
        );
        println!("{} after {:.2}s in world", g.speech, g.time());
        assert!(g.can_talk(id));
        turn(
            &mut c,
            &mut g,
            Channel::Guest(id),
            "I didn't catch that. Which initial did you see on that second tag?",
        );
        let initial = NAMES[g.dream.answer].chars().next().unwrap().to_string();
        assert!(
            g.speech
                .split(|c: char| !c.is_alphanumeric())
                .any(|s| s == initial)
        );
    }
    #[test]
    #[ignore = "real provider, explicitly opt in"]
    fn a_whisper_outside() {
        use crate::{
            game::Follow,
            playtest::{face_actor, walk_to},
        };
        let mut g = Game::new(1737324).unwrap();
        g.journal =
            Some(Journal::create(Path::new(".scratch/live"), &g, Some(Models::default())).unwrap());
        g.start();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let who = Channel::Guest(0);
        face_actor(&mut g, 0).unwrap();
        c.ask(&mut g, who, "Hi", false);
        turn(
            &mut c,
            &mut g,
            who,
            "I'm Rowan. What was that about the last car? Who's leaving with you?",
        );
        let name = NAMES[g.dream.answer];
        assert!(!g.opened.contains("confidence") && !g.dialogue.context(who).contains(name));
        turn(
            &mut c,
            &mut g,
            who,
            "I'll keep it to myself. Follow me, let's get out of earshot.",
        );
        assert_eq!(g.people[0].follow, Some(Follow::Player));
        c.ask(&mut g, Channel::Architect, "open the balcony", false);
        walk_to(&mut g, vec2(8., -12.9)).unwrap();
        for _ in 0..1500 {
            g.tick();
            if g.can_talk(0) && !g.overheard(0) && g.people[0].pos.distance(g.camera.p) < 2.1 {
                break;
            }
        }
        face_actor(&mut g, 0).unwrap();
        assert!(g.can_talk(0) && !g.overheard(0));
        turn(
            &mut c,
            &mut g,
            who,
            "We're alone now. I'll get your second case. Who's taking the last car with you?",
        );
        assert!(!g.opened.contains("confidence") && !g.dialogue.context(who).contains(name));
        for room in ["kitchen", "suites", "garden"] {
            assert!(g.inspect(room));
            turn(
                &mut c,
                &mut g,
                who,
                &format!("Explain what I found in the {room}."),
            );
        }
        assert!(g.opened.contains("confidence") && g.dialogue.context(who).contains(name));
        g.answer(g.dream.answer);
        assert_eq!(g.r.outcome, 1);
    }
    #[test]
    #[ignore = "real provider, explicitly opt in"]
    fn private_witnesses() {
        let paths = Resources::locate().unwrap();
        let mut c = Company::new(&paths, false);
        let mut g = Game::new(1737324).unwrap();
        g.journal =
            Some(Journal::create(Path::new(".scratch/live"), &g, Some(Models::default())).unwrap());
        g.start();
        g.automatic = true;
        let event = g.rule("w.gravity=.2; w.snow=1;", 3).unwrap();
        let ids = g.requests.clone();
        assert!(ids.contains(&0) && ids.len() == 2, "No witness {ids:?}");
        // Only these two witnesses get model turns during the probe.
        g.automatic = false;
        c.poll(&mut g);
        let start = Instant::now();
        let mut last = start;
        while c.sessions.values().any(|s| s.turn.is_some()) {
            let now = Instant::now();
            g.advance(now.duration_since(last).as_secs_f64());
            last = now;
            c.poll(&mut g);
            assert!(start.elapsed() < Duration::from_secs(54));
            thread::sleep(Duration::from_millis(12));
        }
        println!(
            "Event {event:?} took {:?}, sim time {}",
            start.elapsed(),
            g.time()
        );
        assert_eq!(c.sessions.len(), 2);
        for id in ids {
            let a = &g.people[id];
            println!(
                "{} {:?}, route {}, suspicion {}%",
                NAMES[id],
                a.activity,
                a.route.len(),
                a.anxiety
            );
            assert!(a.observation.is_none(), "{} didn't act", NAMES[id]);
        }
        assert!(g.dialogue.history.is_empty());
    }
    #[test]
    #[ignore = "Uses live local Codex models"]
    fn streamed_in_world() {
        let paths = Resources::locate().unwrap();
        let mut c = Company::new(&paths, false);
        let mut g = Game::new(1737324).unwrap();
        g.journal =
            Some(Journal::create(Path::new(".scratch/live"), &g, Some(Models::default())).unwrap());
        g.start();
        let id = g.dream.witness;
        let q = g.people[id].pos;
        g.camera.p = (0..16)
            .map(|i| q + crate::data::heading(i as f32 * std::f32::consts::PI / 8.) * 1.34)
            .find(|&p| {
                g.nav.clear(p)
                    && g.nav
                        .line(crate::data::xz(p, 1.63), crate::data::xz(q, 1.5))
            })
            .unwrap();
        g.camera.yaw = bearing(g.camera.p - q);
        assert!(g.can_talk(id));
        turn(
            &mut c,
            &mut g,
            Channel::Guest(id),
            "Hi, I'm Rowan. What happened to the two bags in the garage? Who loaded them?",
        );
        let witnessed = g.opened.contains("witness") && !g.speech.contains(NAMES[g.dream.answer]);
        turn(
            &mut c,
            &mut g,
            Channel::Guest(id),
            "Tell me my name and please follow me to the garden.",
        );
        println!(
            "Remembers visitor = {}, goal = {}, follow = {:?}",
            g.speech.contains("Rowan"),
            g.people[id].activity,
            g.people[id].follow
        );
        let remembered = g.speech.contains("Rowan");
        let followed = g.people[id].follow == Some(crate::game::Follow::Player);
        g.camera = crate::stage::Camera::default();
        assert!(g.nav.player(g.camera.p, 0.));
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Could you make a brass telescope standing on a wooden tripod, pointing at the stars, with a blue lens, on the aisle at x=1 z=-3?",
        );
        let designed = g.mood.props.iter().any(|p| p.design.is_some());
        println!("Created a new 3D design = {designed}");
        c.stop();
        drop(g);
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        g.start();
        g.journal =
            Some(Journal::create(Path::new(".scratch/live"), &g, Some(Models::default())).unwrap());
        next(&mut g, 0);
        turn(
            &mut c,
            &mut g,
            Channel::Architect,
            "Delay the train by 90 seconds and make gravity 20 percent of normal.",
        );
        println!(
            "Clock = {:?} gravity = {}",
            g.contract().unwrap().platform_seconds(),
            g.mood.gravity
        );
        let after_delay = g.contract().unwrap().platform_seconds();
        assert_eq!(after_delay, Some(300 - g.step_no / 60));
        next(&mut g, 2);
        let offset = vec2(1.64, 0.);
        g.camera.p = g.people[2].pos + offset;
        g.camera.yaw = bearing(offset);
        turn(
            &mut c,
            &mut g,
            Channel::Guest(2),
            "Ada, whose face is missing from the family photos? Who took the pictures?",
        );
        println!("Memory = {:?}", g.contract().unwrap().memory());
        assert!(g.contract().unwrap().memory().is_some());
        g.wake().unwrap();
        assert_eq!(g.contract().unwrap().platform_seconds(), after_delay);
        assert!((g.mood.gravity - 0.2).abs() < 0.001);
        assert!(designed);
        assert!(
            witnessed && remembered && followed,
            "Witness accuracy, recall or action failed"
        );
    }
}

#[cfg(any(test, feature = "ui-checks"))]
fn pipe() -> (Session, Receiver<Value>, mpsc::Sender<Value>) {
    let (input, written) = mpsc::sync_channel(16);
    let (respond, output) = mpsc::channel();
    let session = Session {
        model: backend::Model::Terra,
        completed: None,
        _guard: None,
        input,
        output,
        last_used: None,
        turn: None,
        queued: VecDeque::new(),
    };
    (session, written, respond)
}

#[cfg(feature = "ui-checks")]
impl Company {
    pub fn fixture(res: &Resources) -> (Self, Receiver<Value>, mpsc::Sender<Value>) {
        let mut c = Self::new(res, false);
        let (session, sent, reply) = pipe();
        c.sessions.insert((0, Channel::Architect), session);
        (c, sent, reply)
    }
}
#[cfg(test)]
mod aim_tests;
#[cfg(test)]
mod dialogue_tests {
    use super::*;

    fn rewrite(
        c: &mut Company,
        g: &mut Game,
        sent: &Receiver<Value>,
        reply: &mpsc::Sender<Value>,
        contains: &str,
        code: &str,
    ) {
        let msg = sent
            .try_recv()
            .expect("The typed request must reach the model");
        assert!(
            msg["text"].as_str().is_some_and(|s| s.contains(contains)),
            "Missing request: {contains}"
        );
        reply
            .send(json!({"action":"rewrite","code":code,"weight":1}))
            .unwrap();
        reply.send(json!({"done":true})).unwrap();
        c.poll(g);
        let receipt = sent.try_recv().expect("tool result");
        assert_eq!(receipt["ok"], true, "{receipt}");
    }

    #[test]
    fn repairs_revalidate_the_whole_plan_and_only_one_can_commit() {
        for succeeds in [true, false] {
            let mut g = Game::new(613998).unwrap();
            g.start();
            let who = Channel::Architect;
            let mut c = Company::new(&Resources::locate().unwrap(), false);
            let (session, sent, reply) = pipe();
            c.sessions.insert((0, who), session);
            c.ask(&mut g, who, "Make the snow hang in the air", false);
            let _ = sent.try_recv().unwrap();
            for try_no in 1..=4 {
                let valid = try_no == 4 || (try_no == 3 && succeeds);
                let code = if valid {
                    "w.snow=0.75;timeScale(.5)"
                } else {
                    "w.snow=0.75; timeScale(12)"
                };
                reply.send(json!({"action":"rewrite","code":code})).unwrap();
                c.poll(&mut g);
                let receipt = sent.try_recv().unwrap();
                assert_eq!(receipt["ok"], try_no == 3 && succeeds, "{receipt}");
                if try_no == 2 {
                    assert!(
                        receipt["result"]
                            .as_str()
                            .unwrap()
                            .contains("different construction")
                    );
                }
                if try_no < 3 || !succeeds {
                    assert_eq!(g.mood.snow, 0.);
                }
            }
            assert_eq!(g.mood.time_scale, if succeeds { 0.5 } else { 1. });
        }
    }

    #[test]
    fn sequences_reach_the_architect_intact_and_can_retry_as_one_rule() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let who = Channel::Architect;
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let (session, sent, reply) = pipe();
        c.sessions.insert((0, who), session);
        let ask =
            "In two seconds slow time by half, then in four seconds restore it. Begin a fold now";
        c.ask(&mut g, who, ask, false);
        let prompt = sent.try_recv().unwrap();
        assert!(prompt["text"].as_str().unwrap().contains(ask));
        assert!(g.queue.is_empty());
        for (rate, ok) in [(10, false), (1, true)] {
            let code = format!(
                "fold({{seconds:1}});afterSeconds(2,'timeScale(.5)');afterSeconds(4,'timeScale({rate})')"
            );
            reply.send(json!({"action":"rewrite","code":code})).unwrap();
            c.poll(&mut g);
            let receipt = sent.try_recv().unwrap();
            assert_eq!(receipt["ok"], ok);
            if !ok {
                assert!(receipt["result"].as_str().unwrap().contains("Time scale"));
                assert!(g.queue.is_empty() && g.mood.environment.fold.is_none());
            }
        }
        assert_eq!(g.queue.ids(), [1, 2]);
        reply.send(json!({"delta":"Time is restored."})).unwrap();
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert!(g.dialogue.context(who).contains("Queued #2"));
        g.advance(2.);
        assert!(g.folded() && g.mood.time_scale == 0.5);
        g.advance(4.);
        assert!(g.mood.time_scale == 1. && g.queue.is_empty());
    }
    #[test]
    fn prepared_rule_reads_live_rate_and_reports_only_on_release() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let who = Channel::Architect;
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let (session, sent, reply) = pipe();
        c.sessions.insert((0, who), session);
        c.ask(&mut g, who, "slow time to 20%", false);
        assert_eq!(g.mood.time_scale, 1.);
        rewrite(
            &mut c,
            &mut g,
            &sent,
            &reply,
            "slow time to 20%",
            "timeScale(.2)",
        );
        c.ask(
            &mut g,
            who,
            "In two seconds, double this dream's current speed and give it one quarter gravity",
            false,
        );
        let prompt = sent.try_recv().unwrap();
        assert!(
            prompt["text"]
                .as_str()
                .unwrap()
                .contains("\"timeScale\":0.2")
        );
        c.ask(&mut g, who, "In one second, set time scale to 0.25", false);
        reply.send(json!({"action":"rewrite","code":"timeScale(w.timeScale*2);w.gravity=.25","weight":0})).unwrap();
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert_eq!(sent.try_recv().unwrap()["ok"], true);
        assert_eq!((g.mood.time_scale, g.mood.gravity), (0.2, 1.));
        rewrite(
            &mut c,
            &mut g,
            &sent,
            &reply,
            "set time scale to 0.25",
            "timeScale(.25)",
        );
        g.advance(5.);
        assert_eq!((g.mood.time_scale, g.mood.gravity), (0.25, 1.));
        g.advance(4.);
        assert!(g.queue.is_empty());
        assert_eq!((g.mood.time_scale, g.mood.gravity), (0.5, 0.25));
        let line = g.dialogue.context(who);
        assert!(
            line.contains("Applied #1") && line.contains("0.5×") && line.contains("Gravity"),
            "{line}"
        );
    }

    #[test]
    fn clear_does_not_replay_a_queued_request() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let who = Channel::Architect;
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let (s, sent, reply) = pipe();
        c.sessions.insert((0, who), s);
        c.ask(
            &mut g,
            who,
            "after the dance make a tower of platinum",
            false,
        );
        sent.try_recv().unwrap();
        c.ask(&mut g, who, "lights out", false);
        assert_eq!(c.construction(&g).len(), 2);
        c.ask(&mut g, who, "Please clear the queue!", false);
        c.poll(&mut g);
        assert!(!g.mood.dark && g.queue.is_empty());
        assert!(reply.send(json!({"done":true})).is_err());
        assert!(g.dialogue.context(who).contains("2"));
        assert!(c.construction(&g).iter().all(|x| x.ticket.is_none()));
    }
    #[test]
    fn a_model_scheduled_order_cannot_claim_success_after_cancellation() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let who = Channel::Architect;
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let (s, sent, reply) = pipe();
        c.sessions.insert((0, who), s);
        c.ask(
            &mut g,
            who,
            "Let the lights go out when you count to ten",
            false,
        );
        sent.try_recv().unwrap();
        reply
            .send(json!({"action":"rewrite","code":"inSeconds(10,'w.dark=true')"}))
            .unwrap();
        reply.send(json!({"delta":"The lights are off."})).unwrap();
        c.poll(&mut g);
        assert_eq!(sent.try_recv().unwrap()["ok"], true);
        assert!(!g.mood.dark);
        assert!(g.dialogue.context(who).starts_with("Queued"));
        let row = &c.construction(&g)[0];
        assert_eq!(row.stage, Stage::Waiting);
        let ticket = row.ticket.unwrap();
        reply.send(json!({"done":true})).unwrap();
        c.cancel(&mut g, ticket);
        c.poll(&mut g);
        assert!(g.dialogue.context(who).contains("Cancelled"));
        g.advance(11.);
        assert!(!g.mood.dark && g.queue.is_empty());
    }
    #[test]
    fn uncommitted_streams_cannot_become_finished_edits() {
        for disconnect in [true, false] {
            let mut g = Game::new(613998).unwrap();
            g.start();
            let who = Channel::Architect;
            let mut c = Company::new(&Resources::locate().unwrap(), false);
            let (s, sent, reply) = pipe();
            c.sessions.insert((0, who), s);
            c.ask(&mut g, who, "The whole aisle should be ablaze", false);
            sent.try_recv().unwrap();
            reply
                .send(json!({"delta":"The carpet is burning."}))
                .unwrap();
            if !disconnect {
                reply.send(json!({"done":true})).unwrap();
            }
            drop(reply);
            c.poll(&mut g);
            assert!(!g.mood.fire);
            assert_ne!(g.dialogue.context(who), "The carpet is burning.");
            assert!(g.dialogue.context(who).contains(if disconnect {
                "disconnected"
            } else {
                "No change"
            }));
            assert!(!c.construction(&g).iter().any(|r| r.stage == Stage::Applied));
        }
    }

    #[test]
    fn cancellation_targets_the_displayed_request_and_survives_late_packets() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let who = Channel::Architect;
        g.automatic = false;
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let (session, sent, reply) = pipe();
        c.sessions.insert((0, who), session);
        c.ask(&mut g, who, "Make the ballroom feel like midwinter", false);
        sent.try_recv().unwrap();
        c.ask(&mut g, who, "lights out", false);
        c.ask(&mut g, who, "set gravity to 20%", false);
        c.ask(&mut g, who, "in 10 seconds, make it snow", false);
        let work = c.construction(&g);
        assert_eq!(work.len(), 4);
        let keys: Vec<_> = work.iter().map(|r| r.ticket.unwrap()).collect();
        c.cancel(&mut g, keys[3]);
        assert!(g.queue.is_empty());
        c.cancel(&mut g, keys[1]);
        c.cancel(&mut g, keys[1]);
        assert!(!g.mood.dark);
        reply
            .send(json!({"action":"rewrite","code":"w.dark=true"}))
            .unwrap();
        let (next, requests, answers) = pipe();
        c.reconnect = Some(next);
        c.cancel(&mut g, keys[0]);
        c.poll(&mut g);
        assert!(!g.mood.dark && g.mood.gravity == 1.);
        rewrite(
            &mut c,
            &mut g,
            &requests,
            &answers,
            "set gravity to 20%",
            "w.gravity=.2",
        );
        assert!(c.construction(&g).iter().all(|r| r.ticket.is_none()));
        assert!(!g.mood.dark && (g.mood.gravity - 0.2).abs() < 0.001);
        assert!(reply.send(json!({"done":true})).is_err());
        // A stale click cannot cancel a new request or an accepted edit.
        let (session, sent, reply) = pipe();
        c.sessions.insert((0, who), session);
        c.ask(&mut g, who, "Douse the candles", false);
        sent.try_recv().unwrap();
        c.cancel(&mut g, keys[0]);
        let live = c.construction(&g)[0].ticket.unwrap();
        reply
            .send(json!({"action":"rewrite","code":"w.dark=true"}))
            .unwrap();
        c.poll(&mut g);
        c.cancel(&mut g, live);
        assert!(g.mood.dark && c.construction(&g)[0].stage == Stage::Applied);
    }

    #[test]
    fn construction_tracks_the_tool_and_does_not_replace_guest_speech() {
        use crate::construction::Stage::*;
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.automatic = false;
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let who = Channel::Architect;
        let (session, sent, reply) = pipe();
        c.sessions.insert((0, who), session);
        assert!(c.construction(&g).is_empty());
        let ask = "Give all the feathers a fraction of their weight";
        g.say("Mira    Could you stay?", 15.);
        c.ask(&mut g, who, ask, false);
        sent.try_recv().unwrap();
        assert_eq!(c.construction(&g)[0].stage, Shaping);
        assert_eq!(c.construction(&g)[0].action, ask);
        assert!(g.speech.contains("Could you stay?"));
        reply
            .send(json!({"action":"rewrite","code":"w.fire=true"}))
            .unwrap();
        c.poll(&mut g);
        assert_eq!(sent.try_recv().unwrap()["ok"], false);
        assert_eq!(c.construction(&g)[0].stage, Retrying);
        for _ in 0..660 {
            g.tick();
        }
        g.say("Julian    Wait for me.", 9.);
        assert_eq!(c.construction(&g)[0].stage, Retrying);
        reply
            .send(json!({"action":"rewrite","code":"w.gravity=0.2"}))
            .unwrap();
        c.poll(&mut g);
        assert_eq!(sent.try_recv().unwrap()["ok"], true);
        assert_eq!(c.construction(&g)[0].stage, Applied);
        assert!(c.construction(&g)[0].action.contains("20.0%"));
        reply.send(json!({"delta":"That took a moment."})).unwrap();
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert_eq!(c.construction(&g).len(), 1);
        assert_eq!(c.construction(&g)[0].stage, Applied);
        assert!(g.speech.contains("Wait for me"));
        for _ in 0..360 {
            g.tick();
        }
        assert!(c.construction(&g).is_empty());
    }

    #[test]
    fn building_a_timed_edit_shows_the_action_and_cue_without_private_instructions() {
        use crate::construction::Stage::*;
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.automatic = false;
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let who = Channel::Architect;
        let (session, sent, reply) = pipe();
        c.sessions.insert((0, who), session);
        c.ask(
            &mut g,
            who,
            "in 10 seconds, turn the ballroom into midnight",
            false,
        );
        sent.try_recv().unwrap();
        c.ask(&mut g, who, "pull moonlight in through the glass", false);
        let work = c.construction(&g);
        assert_eq!(work.len(), 2);
        assert_eq!(work[0].stage, Shaping);
        assert_eq!(work[0].action, "turn the ballroom into midnight");
        assert_eq!(work[0].hint, "in 10s");
        assert_eq!(work[1].stage, Pending);
        reply
            .send(json!({"action":"rewrite","code":"w.dark=true"}))
            .unwrap();
        c.poll(&mut g);
        assert_eq!(sent.try_recv().unwrap()["ok"], true);
        let work = c.construction(&g);
        assert_eq!(work.len(), 2);
        assert!(
            work.iter()
                .any(|s| s.stage == Waiting && s.ticket == Some(Ticket::Order(1)))
        );
        assert!(!g.mood.dark);
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        sent.try_recv().unwrap();
        assert_eq!(c.construction(&g)[0].stage, Shaping);
        for _ in 0..600 {
            g.tick();
        }
        assert!(g.mood.dark);
        let work = c.construction(&g);
        assert_eq!(work.len(), 2);
        assert_eq!(work[1].stage, Applied);
        drop(reply);
        c.poll(&mut g);
        assert_eq!(c.construction(&g)[0].stage, Failed);
        assert!(g.queue.is_empty());
    }

    #[test]
    fn a_carpet_fire_during_dance_preparation_does_not_wait_for_the_song() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        for _ in 0..(g.dream.program().at("dance") as usize - 4) * 60 {
            g.tick();
        }
        let r = g.director.current.as_ref().unwrap();
        assert_eq!(r.cue.id, "dance");
        assert_eq!(r.phase, crate::events::Phase::Assembling);
        let mut c = Company::new(&Resources::locate().unwrap(), true);
        c.ask(
            &mut g,
            Channel::Architect,
            "the carpet should catch fire as they prepare to dance",
            false,
        );
        assert_eq!(g.queue.ids(), vec![1]);
        g.tick();
        assert!(g.mood.fire && g.queue.is_empty() && !g.director.live());
        assert!(
            g.dialogue
                .context(Channel::Architect)
                .contains("Fire breaks out")
        );
    }
    #[test]
    fn a_change_after_the_photo_leaves_the_current_shot_alone() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        for _ in 0..(g.dream.program().at("portrait") as usize + 4) * 60 {
            g.tick();
        }
        let elapsed = g.director.current.as_ref().unwrap().clock;
        assert!(g.director.live() && elapsed > 3.);
        let mut c = Company::new(&Resources::locate().unwrap(), true);
        let who = Channel::Architect;
        c.ask(
            &mut g,
            who,
            "let mira dress slightly tear after the photo",
            false,
        );
        assert!(
            g.dialogue.context(who).contains("Queued"),
            "{}",
            g.dialogue.context(who)
        );
        assert_eq!(g.director.current.as_ref().unwrap().clock, elapsed);
        assert_eq!(g.r.tension, 0);
        for _ in 0..17 * 60 {
            g.tick();
        }
        assert!(g.director.live());
        assert!(g.people[0].hem_since.is_none());
        for _ in 0..2 * 60 {
            g.tick();
        }
        assert!(g.director.current.is_none());
        assert!(g.latest.contains("hem"), "{}", g.latest);
        assert!(g.people[0].hem_since.is_some());
        assert!(g.people[0].pos.distance(glam::vec2(-0.41, 0.)) < 0.2);
        assert!(g.people[0].look_at.y < 0.32);
        assert!(g.queue.is_empty());
        assert_eq!(g.r.tension, 0);
    }
    #[test]
    fn multiple_orders_wait_for_cues_and_the_local_clock() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let mut c = Company::new(&Resources::locate().unwrap(), true);
        let who = Channel::Architect;
        c.ask(
            &mut g,
            who,
            "When the toast starts, set gravity to 20%",
            false,
        );
        c.ask(&mut g, who, "after the toast, start the first dance", false);
        c.ask(&mut g, who, "in 3 seconds, lights out", false);
        c.ask(&mut g, who, "lights on in 5 seconds", false);
        assert!(!g.mood.dark && g.mood.gravity == 1.);
        g.mode(crate::game::Mode::Paused);
        g.advance(30.);
        g.mode(crate::game::Mode::Play);
        for _ in 0..179 {
            g.tick();
        }
        assert!(!g.mood.dark);
        g.tick();
        assert!(g.mood.dark);
        for _ in 0..120 {
            g.tick();
        }
        assert!(!g.mood.dark);
        for _ in 0..(g.dream.program().at("toast") as usize - 6) * 60 {
            g.tick();
        }
        assert_eq!(g.mood.gravity, 1.);
        for _ in 0..2 * 60 {
            g.tick();
        }
        assert!((g.mood.gravity - 0.2).abs() < 0.001);
        for _ in 0..23 * 60 {
            g.tick();
        }
        assert_eq!(g.director.current.as_ref().unwrap().cue.id, "dance");
    }
    #[test]
    fn late_preparation_preserves_order_and_cannot_restage_the_trigger() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.automatic = false;
        for _ in 0..(g.dream.program().at("portrait") as usize + 21) * 60 {
            g.tick();
        }
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let who = Channel::Architect;
        let (session, sent, reply) = pipe();
        c.sessions.insert((0, who), session);
        c.ask(
            &mut g,
            who,
            "After the photo, give the hall a moonlit glow",
            false,
        );
        sent.try_recv().unwrap();
        // Stage two already prepared orders alongside the stalled one.
        g.queue_request("after the photo, lights on", true)
            .unwrap()
            .unwrap();
        g.queue_request("in 2 seconds set gravity to 20%", true)
            .unwrap()
            .unwrap();
        reply
            .send(json!({"action":"rewrite","code":"stage('portrait')"}))
            .unwrap();
        c.poll(&mut g);
        assert_eq!(sent.try_recv().unwrap()["ok"], false);
        assert!(g.director.live());
        for _ in 0..125 {
            g.tick();
        }
        assert_eq!(g.queue.ids(), vec![1, 2]);
        assert!((g.mood.gravity - 0.2).abs() < 0.001);
        reply
            .send(json!({"action":"rewrite","code":"w.dark=true","weight":0}))
            .unwrap();
        reply.send(json!({"delta":"It happened already."})).unwrap();
        c.poll(&mut g);
        assert_eq!(sent.try_recv().unwrap()["ok"], true);
        assert!(!g.mood.dark);
        g.tick();
        assert!(g.queue.is_empty() && !g.mood.dark);
        assert!((g.mood.gravity - 0.2).abs() < 0.001);
        assert!(g.dialogue.context(who).contains("Applied #2"));
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert!(g.dialogue.context(who).contains("Applied #2"));
    }

    #[test]
    fn cancelled_or_disconnected_preparation_never_executes() {
        for cancel in [false, true] {
            let mut g = Game::new(613998).unwrap();
            g.start();
            g.automatic = false;
            let mut c = Company::new(&Resources::locate().unwrap(), false);
            let who = Channel::Architect;
            let (session, sent, reply) = pipe();
            c.sessions.insert((0, who), session);
            c.ask(
                &mut g,
                who,
                "in a second, bathe the hall in darkness",
                false,
            );
            sent.try_recv().unwrap();
            if cancel {
                c.ask(&mut g, who, "cancel #1", false);
                assert!(
                    reply
                        .send(json!({"action":"rewrite","code":"w.dark=true"}))
                        .is_err()
                );
                c.poll(&mut g);
            } else {
                drop(reply);
                c.poll(&mut g);
            }
            for _ in 0..75 {
                g.tick();
            }
            assert!(g.queue.is_empty() && !g.mood.dark);
        }
    }
    #[test]
    fn cancelling_a_stalled_job_unblocks_the_next_request() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let who = Channel::Architect;
        let (session, sent, _reply) = pipe();
        c.sessions.insert((0, who), session);
        c.ask(
            &mut g,
            who,
            "after the photo give the hall a moonlit glow",
            false,
        );
        sent.try_recv().unwrap();
        c.ask(&mut g, who, "set gravity to 20%", false);
        let (next, requests, answers) = pipe();
        c.reconnect = Some(next);
        c.ask(&mut g, who, "cancel #1", false);
        c.ask(&mut g, who, "lights out", false);
        assert!(g.queue.is_empty() && !g.mood.dark && g.mood.gravity == 1.);
        rewrite(
            &mut c,
            &mut g,
            &requests,
            &answers,
            "set gravity to 20%",
            "w.gravity=.2",
        );
        rewrite(
            &mut c,
            &mut g,
            &requests,
            &answers,
            "lights out",
            "w.dark=true",
        );
        assert!(g.queue.is_empty() && g.mood.dark && (g.mood.gravity - 0.2).abs() < 0.001);
    }

    #[test]
    fn cancelling_after_tool_acceptance_does_not_wait_for_narration() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let who = Channel::Architect;
        let (session, sent, reply) = pipe();
        c.sessions.insert((0, who), session);
        c.ask(
            &mut g,
            who,
            "After the photo, bathe the room in moonlight",
            false,
        );
        sent.try_recv().unwrap();
        reply
            .send(json!({"action":"rewrite","code":"w.dark=true"}))
            .unwrap();
        c.poll(&mut g);
        assert_eq!(sent.try_recv().unwrap()["ok"], true);
        c.ask(&mut g, who, "cancel 1", false);
        assert!(!c.sessions.contains_key(&(0, who)));
        assert!(g.queue.is_empty() && !g.mood.dark);
    }

    #[test]
    fn queued_performances_get_a_turn_each() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        for _ in 0..(g.dream.program().at("portrait") as usize + 4) * 60 {
            g.tick();
        }
        let mut c = Company::new(&Resources::locate().unwrap(), true);
        let who = Channel::Architect;
        c.ask(&mut g, who, "queue the first dance", false);
        c.ask(&mut g, who, "queue the toast", false);
        assert_eq!(g.queue.ids(), vec![1, 2]);
        for _ in 0..26 * 60 {
            g.tick();
        }
        assert_eq!(g.director.current.as_ref().unwrap().cue.id, "dance");
        assert!(g.director.live());
        assert_eq!(g.queue.ids(), vec![2]);
        for _ in 0..40 * 60 {
            g.tick();
        }
        assert_eq!(g.director.current.as_ref().unwrap().cue.id, "toast");
        assert!(g.queue.is_empty());
    }
    #[test]
    fn sending_mira_away_retires_old_invitations_even_on_disconnect() {
        for failure in [false, true] {
            let mut g = Game::new(1737324).unwrap();
            g.start();
            let who = Channel::Guest(0);
            let mut c = Company::new(&Resources::locate().unwrap(), false);
            let (session, sent, reply) = pipe();
            c.sessions.insert((0, who), session);
            c.ask(&mut g, who, "Follow me.", false);
            c.ask(&mut g, who, "Come with me.", false);
            assert!(sent.try_recv().is_ok());
            g.rule("gather('Mira','garden')", 0).unwrap();
            let target = g.people[0].route.clone();
            assert!(!target.is_empty());
            if !failure {
                reply
                    .send(json!({"action":"follow","target":"player","activity":"Coming along"}))
                    .unwrap();
                reply.send(json!({"delta":"I’ll follow you."})).unwrap();
                reply.send(json!({"done":true})).unwrap();
            }
            drop(reply);
            c.poll(&mut g);
            c.poll(&mut g);
            assert_eq!(g.people[0].route, target);
            assert_eq!(g.dialogue.waiting[0], 0.);
            assert!(g.people[0].follow.is_none());
            assert!(g.dialogue.history.is_empty());
        }
    }
    #[test]
    fn an_escort_follows_the_speaker_through_a_change_of_course() {
        use crate::{
            game::Follow,
            playtest::{face_actor, walk_to},
        };
        use glam::vec2;
        for target in ["garden", "Rowan", "player"] {
            let mut g = Game::new(1737324).unwrap();
            g.start();
            let mut c = Company::new(&Resources::locate().unwrap(), false);
            let (session, sent, reply) = pipe();
            let who = Channel::Guest(0);
            c.sessions.insert((0, who), session);
            face_actor(&mut g, 0).unwrap();
            c.ask(
                &mut g,
                who,
                "Call me Rowan and follow me to the garden.",
                false,
            );
            assert!(
                sent.try_recv().unwrap()["text"]
                    .as_str()
                    .unwrap()
                    .contains("target player")
            );
            reply
                .send(json!({"action":"follow","target":target,"activity":"Walking together"}))
                .unwrap();
            reply.send(json!({"done":true})).unwrap();
            c.poll(&mut g);
            assert_eq!(sent.try_recv().unwrap()["ok"], true);
            assert_eq!(g.people[0].follow, Some(Follow::Player));
            // Divert toward the kitchens after starting toward the garden.
            for end in [vec2(0., -5.), vec2(-7., -3.)] {
                walk_to(&mut g, end).unwrap();
                for _ in 0..60 * 12 {
                    if g.people[0].pos.distance(g.camera.p) < 2.2 {
                        break;
                    }
                    g.tick();
                }
                assert!(
                    g.people[0].pos.distance(g.camera.p) < 2.2,
                    "at {end} with {target}"
                );
                assert_eq!(g.people[0].follow, Some(Follow::Player));
            }
        }
        for phrase in [
            "don't follow me",
            "Follow meadows",
            "Walk with Leon",
            "Stop following me",
        ] {
            assert!(!crate::guest::escort(phrase));
        }
    }
    #[test]
    fn a_gathering_overrides_a_follow_reply_in_the_same_tick() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let (session, guest_sent, guest_reply) = pipe();
        let (plan, plan_sent, plan_reply) = pipe();
        let mira = Channel::Guest(0);
        c.sessions.insert((0, mira), session);
        c.sessions.insert((0, Channel::Architect), plan);
        c.ask(&mut g, mira, "Follow me.", false);
        c.ask(&mut g, mira, "Come with me.", false);
        c.ask(
            &mut g,
            Channel::Architect,
            "Invite Mira out to the garden.",
            false,
        );
        guest_sent.try_recv().unwrap();
        plan_sent.try_recv().unwrap();
        assert!(g.dialogue.waiting[0] > 0.);
        plan_reply
            .send(json!({"action":"rewrite","code":"gather('Mira','garden')"}))
            .unwrap();
        guest_reply
            .send(json!({"action":"follow","target":"player","activity":"Keeping up"}))
            .unwrap();
        guest_reply.send(json!({"done":true})).unwrap();
        let start = g.people[0].pos;
        c.poll(&mut g);
        assert_eq!(plan_sent.try_recv().unwrap()["ok"], true);
        assert_eq!(g.dialogue.waiting[0], 0.);
        assert!(g.people[0].follow.is_none());
        // She turns round before she sets off.
        for _ in 0..90 {
            g.tick();
        }
        assert!(start.distance(g.people[0].pos) > 0.08);
    }
    #[test]
    fn a_late_confirmation_cannot_overwrite_a_newer_edit() {
        for failure in [false, true] {
            let mut g = Game::new(1737324).unwrap();
            g.start();
            let who = Channel::Architect;
            let mut c = Company::new(&Resources::locate().unwrap(), false);
            let (session, sent, reply) = pipe();
            c.sessions.insert((0, who), session);
            c.ask(
                &mut g,
                who,
                "Give the air one fifth its familiar weight.",
                false,
            );
            assert!(sent.try_recv().is_ok());
            reply
                .send(json!({"action":"rewrite","code":"w.gravity=0.2"}))
                .unwrap();
            c.poll(&mut g);
            assert_eq!(sent.try_recv().unwrap()["ok"], true);
            assert!((g.mood.gravity - 0.2).abs() < 1e-5);
            c.ask(&mut g, who, "reset gravity", false);
            assert_eq!(g.mood.gravity, 0.2);
            if !failure {
                reply.send(json!({"delta":"Gravity is now 20%."})).unwrap();
                reply.send(json!({"done":true})).unwrap();
                c.poll(&mut g);
                rewrite(
                    &mut c,
                    &mut g,
                    &sent,
                    &reply,
                    "reset gravity",
                    "w.gravity=1",
                );
            }
            drop(reply);
            c.poll(&mut g);
            assert_eq!(g.mood.gravity, 1.);
            let history = &g.dialogue.history;
            assert_eq!(history.len(), 2);
            assert_eq!(history[0].question, "reset gravity");
            assert!(history[1].said.contains("20.0%"));
            assert!(history[0].said.contains("100.0%"));
            assert_eq!(g.dialogue.context(who), history[0].said);
            assert!(c.construction(&g)[0].action.contains("100.0%"));
        }
    }
    #[test]
    fn messages_wait_in_notes_and_return_to_the_right_speaker() {
        use crate::game::Mode;
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let who = Channel::Guest(7);
        let (mut s, _out, reply) = pipe();
        s.begin(&mut g, who, "My name is Rowan.", false).unwrap();
        g.mode(Mode::Notes(None));
        let step = g.step_no;
        for _ in 0..1000 {
            g.advance(0.08);
        }
        assert_eq!(g.step_no, step);
        g.mode(Mode::Play);
        s.receive(&mut g, who).unwrap();
        g.rule("timeScale(.05)", 0).unwrap();
        g.advance(51.); // even a late poll must drain completed replies first
        reply
            .send(json!({"delta":"Good to meet you, Rowan."}))
            .unwrap();
        reply.send(json!({"done":true})).unwrap();
        s.receive(&mut g, who).unwrap();
        assert!(s.turn.is_none());
        assert!(g.dialogue.context(who).contains("Rowan"));
        g.listen(Channel::Guest(6), "Only for Inez", "Secret lantern");
        let (mut second, written, _reply) = pipe();
        second
            .begin(&mut g, who, "What is my name?", false)
            .unwrap();
        let earlier = written.try_recv().unwrap()["text"].to_string();
        assert!(earlier.contains("My name is Rowan") && !earlier.contains("Secret lantern"));
        g.advance(51.);
        assert!(g.time() < 6. && g.ui_time() >= 102.);
        assert!(second.receive(&mut g, who).is_err());
    }
    #[test]
    fn an_action_only_turn_starts_walking_before_done() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let (mut s, out, reply) = pipe();
        let who = Channel::Guest(0);
        s.begin(&mut g, who, "Follow me.", false).unwrap();
        reply.send(json!({"action":"follow","target":"player","activity":"Following the stranger","suspicion":0})).unwrap();
        s.receive(&mut g, who).unwrap();
        assert!(out.try_recv().unwrap().get("text").is_some());
        assert_eq!(out.try_recv().unwrap()["ok"], true);
        assert_eq!(g.dialogue.waiting[0], 0.);
        let pos = g.people[0].pos;
        for _ in 0..18 {
            g.tick();
        }
        assert!(pos.distance(g.people[0].pos) > 0.02);
        reply.send(json!({"done":true})).unwrap();
        s.receive(&mut g, who).unwrap();
        assert!(g.speech.contains("come with you"));
        assert_eq!(g.dialogue.history.len(), 1);
        assert_eq!(g.people[0].follow, Some(crate::game::Follow::Player));
    }
    #[test]
    fn disconnect_preserves_queued_local_commands_once() {
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        g.start();
        g.camera.p = g.people[0].pos + glam::vec2(0., 1.6);
        g.enter_dream().unwrap();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let (s, _written, replies) = pipe();
        let who = Channel::Architect;
        c.sessions.insert((g.scene_id(), who), s);
        c.ask(&mut g, who, "Redecorate the railway.", false);
        c.ask(&mut g, who, "Delay the train for 15 seconds", false);
        assert_eq!(g.contract().unwrap().platform_seconds(), Some(210));
        drop(replies);
        c.poll(&mut g);
        c.poll(&mut g);
        assert_eq!(g.contract().unwrap().platform_seconds(), Some(225));
        assert_eq!(g.dialogue.history.len(), 2);
    }
    #[test]
    fn stale_thought_cannot_delay_a_player() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let mut c = Company::new(&Resources::locate().unwrap(), false);
        let (s, written, _replies) = pipe();
        let who = Channel::Guest(4);
        c.sessions.insert((0, who), s);
        c.ask(&mut g, who, "", true);
        assert!(written.try_recv().is_ok());
        // No provider or network. The stalled pipe must be dropped before
        // immediate fallback, even if the next provider is unavailable.
        c.offline = true;
        c.ask(&mut g, who, "Follow me", false);
        assert!(!c.sessions.contains_key(&(0, who)));
        assert_eq!(g.people[4].follow, Some(crate::game::Follow::Player));
    }
    #[test]
    fn warm_pool_and_queued_architect_keep_user_priority() {
        let resources = Resources::locate().unwrap();
        let mut g = Game::new(1737324).unwrap();
        g.start();
        let mut c = Company::new(&resources, false);
        let (s, written, reply) = pipe();
        let who = Channel::Architect;
        let d = g.scene_id();
        c.sessions.insert((d, who), s);
        c.ask(&mut g, who, "Rearrange the furniture.", false);
        c.ask(&mut g, who, "gravity 20%", false);
        assert_eq!(g.mood.gravity, 1.);
        assert!(written.try_recv().is_ok());
        reply.send(json!({"delta":"The tables are set."})).unwrap();
        reply.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert_eq!(g.mood.gravity, 1.);
        rewrite(
            &mut c,
            &mut g,
            &written,
            &reply,
            "gravity 20%",
            "w.gravity=.2",
        );
        assert!((g.mood.gravity - 0.2).abs() < 1e-6);
        assert!(written.try_recv().is_err());
        for n in 1..=12 {
            assert!(c.reserve(d, false));
            c.sessions.insert((n, Channel::Guest(0)), pipe().0);
            assert!(c.sessions.len() <= WARM_LIMIT);
            assert!(c.sessions.contains_key(&(d, who)));
        }
    }
    #[test]
    fn instant_greetings_stay_in_their_conversation_and_layer() {
        let resources = Resources::locate().unwrap();
        let mut g = Game::new(1737324).unwrap();
        g.enable_frame();
        g.start();
        let mut cast = Company::new(&resources, false);
        let who = Channel::Guest(0);
        cast.ask(&mut g, who, "Hi, Mira!", false);
        assert!(cast.sessions.is_empty());
        let line = g.dialogue.context(who).to_string();
        assert!(line.contains("picture") && g.speech.contains(&line));
        assert!(g.prompt_for(who, "Which one?", false).contains(&line));
        assert!(
            !g.prompt_for(Channel::Guest(1), "Hello", false)
                .contains(&line)
        );
        assert!(
            !g.prompt_for(Channel::Architect, "Hi", false)
                .contains(&line)
        );
        assert!(g.greeting(0, "Hi, I’m Ella.").is_none());
        g.camera.p = g.people[0].pos + glam::vec2(0., 1.3);
        g.enter_dream().unwrap();
        assert!(g.dialogue.history.is_empty());
        cast.ask(&mut g, who, "hello", false);
        assert!(g.dialogue.context(who).contains("leave"));
        g.wake().unwrap();
        assert_eq!(g.dialogue.context(who), line);
        assert!(cast.sessions.is_empty());
    }
    #[test]
    fn a_location_claim_needs_sight_or_a_real_sighting() {
        let mut g = Game::new(1737324).unwrap();
        g.people[1].pos = g.people[0].pos + glam::vec2(0.54, 0.);
        g.remember_faces();
        let original = g.area_label(g.people[1].pos);
        g.people[1].pos = glam::vec2(0., 13.);
        assert!(!g.sighted(0, 1));
        let answer = g.local_reply(0, "Where is Julian?");
        assert!(answer.contains(original) && !answer.contains("garage"));
        g.step_no += 60 * 76;
        assert!(g.local_reply(0, "Where is Julian?").contains("haven’t"));
    }
    #[test]
    fn frozen_guest_cannot_speak_or_act_on_inflight_chat_including_freeze_thaw() {
        let resources = Resources::locate().unwrap();
        let mut g = Game::new(1737324).unwrap();
        g.start();

        // Part 1: Freezing mid-turn makes the turn stale so actions and deltas are ignored.
        let (mut s, out, reply) = pipe();
        let mira = Channel::Guest(0);
        s.begin(&mut g, mira, "Follow me.", false).unwrap();
        assert!(out.try_recv().unwrap().get("text").is_some());
        g.rule("stasis('Mira', true)", 1).unwrap();
        assert!(s.turn.as_ref().unwrap().stale(&g, mira));
        reply
            .send(json!({"action":"follow","target":"player","activity":"Following","suspicion":0}))
            .unwrap();
        reply.send(json!({"delta":"Right behind you."})).unwrap();
        reply.send(json!({"done":true})).unwrap();
        s.receive(&mut g, mira).unwrap();
        assert_eq!(out.try_recv().unwrap()["ok"], false);
        assert!(g.people[0].follow.is_none());
        assert_eq!(g.people[0].speaking, 0.);
        assert!(g.dialogue.history.is_empty());

        // Part 2: Freeze-thaw before poll supersedes the pre-freeze turn and backlog.
        let mut c = Company::new(&resources, false);
        let (s2, out2, reply2) = pipe();
        let julian = Channel::Guest(1);
        c.sessions.insert((0, julian), s2);
        c.ask(&mut g, julian, "Follow me.", false);
        c.ask(&mut g, julian, "Come to the bar.", false);
        assert!(out2.try_recv().unwrap().get("text").is_some());
        g.rule("stasis('Julian', true)", 1).unwrap();
        g.rule("stasis('Julian', false)", 1).unwrap();
        reply2
            .send(json!({"action":"follow","target":"player","activity":"Following","suspicion":0}))
            .unwrap();
        reply2.send(json!({"delta":"Coming."})).unwrap();
        reply2.send(json!({"done":true})).unwrap();
        c.poll(&mut g);
        assert!(!c.sessions.contains_key(&(0, julian)));
        assert!(g.people[1].follow.is_none());
        assert_eq!(g.people[1].speaking, 0.);
        assert!(g.dialogue.history.is_empty());

        // Part 3: Company::ask ignores a currently frozen guest completely.
        let mut offline = Company::new(&resources, true);
        let before_speech = g.speech.clone();
        offline.ask(&mut g, mira, "Hello!", false);
        assert_eq!(g.speech, before_speech);
        assert!(g.dialogue.history.is_empty());
        assert!(offline.sessions.is_empty());
    }
}
