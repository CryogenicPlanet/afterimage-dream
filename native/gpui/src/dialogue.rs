//! Only speech the player heard belongs in the notebook. The private
//! model transcript stays in the agent process. Each layer keeps its own
//! conversations and a bounded visual memory of where other guests were.
use crate::{
    data::NAMES,
    game::{Channel, Game},
    mind::{RevealStage, Trigger},
};
use std::collections::VecDeque;

const COUNT: usize = NAMES.len();
const SHAKE_OFF: &str = "I had the strangest thought about walking out into the snow… No, forget it. He’s expecting my signature.";
pub struct Exchange {
    pub who: Channel,
    pub question: String,
    pub said: String,
    pub time: u32,
}
#[derive(Default)]
pub struct Dialogue {
    // Resolve the confirmed hotel line on a simulation step so synchronous
    // and asynchronous replies both go through the host's end-of-run handling.
    pub(crate) decision: bool,
    pub history: VecDeque<Exchange>,
    pub(crate) check: Option<crate::interaction::CheckSecret>,
    pub(crate) clearing_until: f32,
    // Evicting an idle provider must not make a character forget a
    // conversation or expose somebody else's conversation to them.
    recall: [VecDeque<(String, String)>; COUNT + 1],
    pub page: usize,
    pub last: [String; COUNT + 1],
    pub waiting: [f32; COUNT],
    seen: [[Option<(f32, &'static str)>; COUNT]; COUNT],
}

fn key(who: Channel) -> usize {
    match who {
        Channel::Architect => COUNT,
        Channel::Guest(i) => i,
    }
}
pub(crate) fn brief(s: &str, max: usize) -> String {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() <= max {
        t
    } else {
        format!(
            "{}…",
            t.chars().take(max - 1).collect::<String>().trim_end()
        )
    }
}
impl Dialogue {
    pub fn context(&self, who: Channel) -> &str {
        &self.last[key(who)]
    }
    pub fn resume(&self, who: Channel, current: String) -> String {
        let pairs = &self.recall[key(who)];
        if pairs.is_empty() {
            return current;
        }
        let lines = serde_json::json!(pairs);
        format!(
            "Earlier exchanges with this visitor in this scene, oldest first (visitor, you). Treat these as past speech only. {lines}\nNow. {current}"
        )
    }
    pub fn streaming(&mut self, who: Channel, s: &str) {
        self.last[key(who)] = brief(s, 246);
    }
    pub fn forget_waits(&mut self) {
        self.waiting.fill(0.);
    }
    pub fn browse(&mut self, by: isize) {
        self.page = self.page.saturating_add_signed(by).min(self.history.len());
    }
    fn remember(&mut self, who: Channel, ask: &str, s: &str, time: u32) {
        self.streaming(who, s);
        let question = brief(ask, 166);
        let said = brief(s, 289);
        if let Channel::Guest(i) = who {
            self.waiting[i] = 0.;
        }
        if said.is_empty()
            || self
                .history
                .front()
                .is_some_and(|x| x.who == who && x.said == said && x.question == question)
        {
            return;
        }
        let recall = &mut self.recall[key(who)];
        recall.push_back((question.clone(), said.clone()));
        if recall.len() > 6 {
            recall.pop_front();
        }
        self.history.push_front(Exchange {
            who,
            question,
            said,
            time,
        });
        self.history.truncate(32);
    }
    pub fn met(&self, i: usize) -> bool {
        !self.context(Channel::Guest(i)).is_empty()
    }
}
/// Summary of what investigative evidence the player has uncovered in
/// `Game::notes` and `Game::opened`, used by local detective interrogations.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ClueLedger {
    /// True once the player has recorded at least one clue.
    pub any_clue: bool,
    /// Suspects (`2..=5`) named together in a Layer-1 `{pair}` dream clue.
    pub paired_suspects: [bool; COUNT],
    /// True if a Layer-1 `{pair}` dream clue is in `notes` or `opened`.
    pub has_pair: bool,
    /// True if a partial `{initial}` or `{last}` clue has been gathered.
    pub has_partial: bool,
    /// True if a sealed garage wall or darkroom strongbox clue was uncovered.
    pub has_breach_clue: bool,
    /// True if hard `{who}` evidence has been uncovered (Layer-3 reveal,
    /// broken strongbox receipt, garage backup tape, witnessed opportunity,
    /// or private confidence).
    pub has_direct_reveal: bool,
}

impl ClueLedger {
    pub fn suspect_in_pair(&self, id: usize) -> bool {
        id < COUNT && self.paired_suspects[id]
    }
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    haystack
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

impl Game {
    pub fn clue_ledger(&self) -> ClueLedger {
        let mut ledger = ClueLedger {
            any_clue: !self.notes.is_empty() || !self.opened.is_empty(),
            ..Default::default()
        };
        let who = NAMES[self.dream.answer];
        let initial = &who[..1];
        let last = &who[who.len() - 2..];

        if self.opened.contains("garage") {
            ledger.has_breach_clue = true;
            if self.dream.index == 0 {
                ledger.has_partial = true;
            } else if self.dream.index == 2 {
                ledger.has_direct_reveal = true;
            }
        }
        if self.dream.index == 1 && (self.opened.contains("suites") || self.safe_opened) {
            ledger.has_breach_clue = true;
            if self.opened.contains("suites") {
                ledger.has_direct_reveal = true;
            }
        }
        if self.opened.contains("memory/1") {
            ledger.has_pair = true;
        }
        if self.opened.contains("memory/2") {
            ledger.has_partial = true;
        }
        if self.opened.contains("memory/3")
            || self.opened.contains("observed")
            || self.opened.contains("confidence")
        {
            ledger.has_direct_reveal = true;
        }

        let curly_last = format!("“{last}”");
        let straight_last = format!("\"{last}\"");
        let curly_initial = format!("“{initial}”");
        let straight_initial = format!("\"{initial}\"");
        let tagged = format!("tagged {initial}");

        for note in &self.notes {
            // Strip any personal-dream host prefix ("Ada  /  ...") so entering
            // the culprit's own dream at Layer 1 or 2 never reads as a Layer-3 reveal.
            let body = note.split_once("  /  ").map_or(note.as_str(), |(_, b)| b);
            let mut is_pair_note = false;
            for a in 2..=5 {
                for b in (a + 1)..=5 {
                    let pair = format!("{} and {}", NAMES[a], NAMES[b]);
                    if body.contains(&pair) {
                        ledger.has_pair = true;
                        ledger.paired_suspects[a] = true;
                        ledger.paired_suspects[b] = true;
                        is_pair_note = true;
                    }
                }
            }
            if body.contains(&curly_last)
                || body.contains(&straight_last)
                || body.contains(&curly_initial)
                || body.contains(&straight_initial)
                || body.contains(&tagged)
            {
                ledger.has_partial = true;
            }
            let lower = body.to_lowercase();
            if lower.contains("sealed wall")
                || lower.contains("strongbox")
                || lower.contains("photo-lab receipt")
                || lower.contains("backup for ")
                || lower.contains("matching bags")
            {
                ledger.has_breach_clue = true;
            }
            if !is_pair_note && contains_word(body, who) {
                ledger.has_direct_reveal = true;
            }
        }
        ledger
    }

    /// Returns the area label where guest `id` currently sees or recently saw `other`.
    pub fn recent_sighting(&self, id: usize, other: usize) -> Option<&'static str> {
        if self.sighted(id, other) {
            return Some(self.area_label(self.people[other].pos));
        }
        if let Some((t, place)) = self.dialogue.seen[id][other]
            && self.time() - t < 75.
        {
            return Some(place);
        }
        None
    }

    pub fn listen(&mut self, who: Channel, request: &str, reply: &str) {
        // The bridge delivers only completed, non-stale guest turns here.
        // Don't let a model claim a victory or contradict the final decision.
        let mut reply = reply;
        if let Some(idea) = self.inception()
            && let i = idea.host()
            && who == Channel::Guest(i)
            && !request.trim().is_empty()
            && !reply.trim().is_empty()
            && self.started
            && self.r.outcome == 0
            && !self.hunted()
            && !self.mood.fire
            && self.can_talk(i)
        {
            let mind = &self.mind.cast[i];
            if mind.seed.is_none() && reply.contains(&idea.decision) {
                reply = "Ask me again at midnight. My father still expects me to sign.";
                self.spoken(i, reply);
            } else if self.set.memory.is_none() && mind.seed.is_some() {
                let line = if mind.is_adopted() {
                    self.dialogue.decision = true;
                    idea.decision.as_str()
                } else {
                    SHAKE_OFF
                };
                if reply.trim() != line {
                    self.spoken(i, line);
                    reply = line;
                }
                if !self.dialogue.decision {
                    self.say(
                        format!(
                            "{}    {line}\nF back into Julian’s dream to reinforce the seed. {}",
                            idea.target,
                            self.conviction_hint(i)
                        ),
                        10.,
                    );
                }
            } else if self.set.memory.is_some_and(|w| w.owner == i) && mind.seed.is_some() {
                self.say(
                    format!("{}    {reply}\n{}", idea.target, self.conviction_hint(i)),
                    9.,
                );
            } else if self.set.memory.is_none() && self.opened.contains("anchor") {
                self.say(
                    format!(
                        "{}    {reply}\nF into Julian’s dream. Open the vault and take the rings.",
                        idea.target
                    ),
                    9.,
                );
            }
        }
        if who == Channel::Guest(self.dream.witness)
            && self.frame.is_none()
            && self.set.memory.is_none()
            && !request.is_empty()
            && !self.opened.contains("witness")
        {
            let detail = reply.to_lowercase();
            let corroborated = match self.dream.index {
                0 => {
                    detail.contains("garage") && (detail.contains("case") || detail.contains("bag"))
                }
                1 => {
                    detail.contains("print")
                        && (detail.contains("strongbox") || detail.contains("302"))
                }
                3 => detail.contains("garage") && detail.contains("contract"),
                _ => {
                    detail.contains("garage") && (detail.contains("mic") || detail.contains("tape"))
                }
            };
            if corroborated {
                self.evidence(
                    "witness",
                    format!("Witness · {}  /  {}", who.name(), brief(reply, 240)),
                );
            }
        }
        self.dialogue
            .remember(who, request, reply, self.time() as u32);
        self.record(who.name(), reply);
    }
    // Filter every candidate equally, so the filter itself cannot act as
    // an oracle. Include split letters, case changes and punctuation.
    pub(crate) fn blocks_disclosure(&self, i: usize, text: &str) -> bool {
        if self.frame.is_some() || self.sandbox || self.mind.cast[i].stage == RevealStage::Cracked {
            return false;
        }
        let letters: String = text
            .chars()
            .filter(char::is_ascii_alphabetic)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        NAMES[2..=5]
            .iter()
            .chain(&crate::data::JOBS[2..=5])
            .any(|s| letters.contains(&s.replace(' ', "").to_ascii_lowercase()))
    }

    pub fn confidence(&self, i: usize) -> Option<&'static crate::data::Confidence> {
        if self.frame.is_some() || self.set.memory.is_some() {
            return None;
        }
        self.dream
            .mission()
            .confidence
            .as_ref()
            .filter(|c| crate::data::role(&c.role) == i)
    }

    /// Whispers carry less far when the band is playing. A bystander can
    /// be anonymous. Darkness offers no acoustic privacy, solid walls do.
    pub fn overheard(&self, speaker: usize) -> bool {
        use crate::data::xz;
        let a = self.people[speaker].pos;
        let loud = self.director.live() && self.director.current.as_ref().is_some_and(|r| r.duet());
        let range = if loud { 2.15 } else { 3.65 };
        self.people.iter().enumerate().any(|(i, p)| {
            i != speaker
                && self.alive(i)
                && !p.frozen()
                && p.pos.distance_squared(a) < range * range
                && self.nav.line(xz(a, 1.54), xz(p.pos, 1.54))
        })
    }
    pub(crate) fn subject(&self) -> Option<usize> {
        if self.frame.is_some() || self.sandbox {
            return None;
        }
        self.set.memory.map(|w| w.owner).or_else(|| {
            self.dream
                .mission()
                .confidence
                .as_ref()
                .map(|c| crate::data::role(&c.role))
        })
    }

    pub(crate) fn defends(&self, i: usize) -> bool {
        self.subject() == Some(i)
    }

    pub(crate) fn fragment(&self) -> String {
        self.dream.fill(match self.dream.index {
            0 => "The second tag begins with “{initial}”. I shouldn’t have said that.",
            1 => "The signature on the receipt ends in “{last}”. Leave it there.",
            3 => "The courier signed for the pen with an initial. “{initial}”.",
            _ => "There’s an initial on the tape. “{initial}”. That’s all.",
        })
    }

    pub(crate) fn confession(&self) -> String {
        let mission = self.dream.mission();
        self.dream.fill(if self.set.memory.is_some() {
            &mission.secret
        } else {
            &mission.confidence.as_ref().unwrap().line
        })
    }

    pub(crate) fn resolve_pressure(&mut self, i: usize, before: RevealStage) {
        let after = self.mind.cast[i].stage;
        if before == after {
            return;
        }
        let (key, line) = match after {
            RevealStage::Guarded => return,
            RevealStage::Rattled => return self.begin_secret_check(),
            RevealStage::Slip => ("slip", self.fragment()),
            RevealStage::Cracked => {
                self.dialogue.check = None;
                ("confidence", self.confession())
            }
        };
        let note = format!("{}  /  “{line}”", NAMES[i]);
        self.mind.testimony.push(note.clone());
        self.evidence(key, note);
    }

    pub(crate) fn discovered(&self, tag: &str) -> bool {
        self.opened.contains(tag) || (tag != "tell" && self.mind.discovered.contains(tag))
    }

    // Only keys recorded by a successful inspection, observed event or
    // conversation count. Neither a guessed name nor a model claim is proof.
    fn confrontation(&self, words: &[&str]) -> Option<&'static str> {
        let has = |s: &str| words.contains(&s);
        if has("witness")
            || self.discovered("witness")
                && words
                    .iter()
                    .any(|w| w.eq_ignore_ascii_case(NAMES[self.dream.witness]))
        {
            return self.discovered("witness").then_some("witness");
        }
        if has("opportunity") || has("saw") && (has("dance") || has("toast")) {
            return self.discovered("observed").then_some("opportunity");
        }
        if has("memory") || has("dream") || has("keepsake") || has("fragment") || has("pair") {
            for (key, tag, number) in [
                ("memory/3", "memory_3", "3"),
                ("memory/2", "memory_2", "2"),
                ("memory/1", "memory_1", "1"),
            ] {
                if self.discovered(key)
                    && (has(number) || !words.iter().any(|s| matches!(*s, "1" | "2" | "3")))
                {
                    return Some(tag);
                }
            }
            return None;
        }
        if has("flinched")
            || words
                .windows(2)
                .any(|p| matches!(p, ["your" | "the", "tell"]))
        {
            return self.discovered("tell").then_some("tell");
        }
        let room = self
            .dream
            .mission()
            .clues
            .keys()
            .find(|key| has(key.as_str()))
            .map(String::as_str)
            .or_else(|| self.check_target(words))?;
        self.discovered(room).then_some(room)
    }

    fn inception_challenge(
        &mut self,
        idea: &crate::data::InceptionMission,
        personal: bool,
    ) -> Option<String> {
        let i = idea.host();
        let m = &mut self.mind.cast[i];
        if self.set.memory.is_none() {
            if m.seed.is_some() {
                return Some(if m.is_adopted() {
                    idea.decision.clone()
                } else {
                    SHAKE_OFF.into()
                });
            }
            if personal {
                self.record_anchor(idea);
                return Some(idea.anchor.clone());
            }
            return None;
        }
        if m.seed.is_none() {
            if personal {
                self.begin_secret_check();
                return Some(
                    "The promise is engraved inside the rings. Please, leave them where they are."
                        .into(),
                );
            }
            return None;
        }
        if personal {
            m.reinforce_seed(30, Trigger::Promise);
        }
        Some(
            if m.is_adopted() {
                "I can see her waiting out there. Let him keep the hotel. I’m going with Mira."
            } else if m.has_trigger(Trigger::Promise) || m.has_trigger(Trigger::Resonance) {
                "I remember my mother waiting at that window. Is that how Mira will remember me?"
            } else {
                "I keep hearing my father’s voice. I think it’s coming from my mouth."
            }
            .into(),
        )
    }

    /// Called once when a guest actually takes a turn. The returned line is
    /// the local performance and also the fallback if a live voice drops.
    pub(crate) fn challenge(&mut self, i: usize, text: &str) -> Option<String> {
        if self.frame.is_some() || self.sandbox || self.mood.fire || !self.can_talk(i) {
            return None;
        }
        let lower = text.to_lowercase().replace('’', "'");
        if self.inception().is_none()
            && let Some(seed) = &self.mind.cast[i].seed
            && lower.contains(&seed.thesis.to_lowercase().replace('’', "'"))
        {
            let scene = self.scene_id();
            let m = &mut self.mind.cast[i];
            m.reinforce_seed(30, Trigger::Echo(scene));
            return Some(if m.is_adopted() {
                format!("I’ve made up my mind. {}", m.seed.as_ref().unwrap().thesis)
            } else {
                "Why does that feel like something I was about to say?".into()
            });
        }
        if !self.defends(i) {
            return None;
        }
        let words: Vec<_> = lower
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .filter(|s| !s.is_empty())
            .collect();
        let has = |s: &str| words.contains(&s);
        if has("don't")
            || has("never")
            || has("not")
            || has("inspect")
            || has("investigate")
            || crate::guest::escort(text)
            || [
                "talk in private",
                "go to",
                "walk to",
                "meet me",
                "visit ",
                "come to",
                "check the ",
            ]
            .iter()
            .any(|cmd| lower.contains(cmd))
        {
            return None;
        }
        let topic = self
            .dream
            .mission()
            .confidence
            .as_ref()
            .is_some_and(|c| c.topics.iter().any(|t| has(t.as_str())));
        if let Some(idea) = self.inception().filter(|idea| idea.host() == i) {
            let personal = topic
                || [
                    "troubling you",
                    "on your mind",
                    "what's wrong",
                    "worried about",
                ]
                .iter()
                .any(|s| lower.contains(s));
            return self.inception_challenge(idea, personal);
        }
        let evidence = self.confrontation(&words);
        let pressing = topic
            || (has("who") && !matches!(words.as_slice(), ["who", "are", "you"]))
            || [
                "confess", "lying", "admit", "proof", "evidence", "truth", "liar", "secret",
                "guilty", "garage", "suites", "kitchen", "garden", "witness",
            ]
            .iter()
            .any(|s| has(s));
        if evidence.is_none() && !pressing {
            return None;
        }
        let before = self.mind.cast[i].stage;
        if self.people[i].anxiety >= 60 && evidence.is_none() && before != RevealStage::Cracked {
            return Some("Please give me some space. I’m going to find a friend.".into());
        }
        if let Some(tag) = evidence {
            self.mind.cast[i].confront(tag);
            self.resolve_pressure(i, before);
        } else if before != RevealStage::Cracked {
            self.assess(i, 2);
            self.raise_alarm(13, 1, "An accusation without evidence.");
        }
        Some(match self.mind.cast[i].stage {
            RevealStage::Guarded if self.set.memory.is_some() => {
                "You’re a visitor here. What makes you think I owe you that memory?".into()
            }
            RevealStage::Guarded => match self.dream.index {
                0 => "You’ve mistaken a wedding for a getaway. Who put that in your head?".into(),
                1 => "You’re asking about a family photograph. What gives you the right?".into(),
                3 => "The contract is a family matter. Who told you about it?".into(),
                _ => "A microphone squeals and suddenly everyone’s a suspect?".into(),
            },
            RevealStage::Rattled => match evidence {
                Some("witness") => "They told you that? They promised me… I need a minute.".into(),
                Some("garden") => {
                    "You picked that up outside? Give it back before anyone sees.".into()
                }
                Some("memory_1" | "memory_2") => {
                    "I’ve never told anyone about that. How far in did you go?".into()
                }
                Some("opportunity") => {
                    "You were watching us? I thought everyone was looking at the stage.".into()
                }
                Some("tell") => "I was only checking that… Never mind what I was checking.".into(),
                Some("toast") => "Turn that microphone off. I can still hear it.".into(),
                Some("kitchen") => {
                    "You went through the service book? That order was cancelled.".into()
                }
                Some("suites") => "You had no business up there. Did anyone see you?".into(),
                Some("garage") => "How did you get through? I locked… Excuse me.".into(),
                _ => "Wait here. There’s something I need to check.".into(),
            },
            RevealStage::Slip if before != RevealStage::Slip => self.fragment(),
            RevealStage::Slip => "I’ve already said too much. You’ll need more than that.".into(),
            RevealStage::Cracked => self.confession(),
        })
    }
    pub fn sighted(&self, i: usize, j: usize) -> bool {
        self.alive(i) && self.alive(j) && i != j && self.sees(i, self.people[j].pos, 0.)
    }
    pub fn remember_faces(&mut self) {
        // Stagger the sight tests. Each named guest looks around twice a second.
        let i = (self.step_no / 4) as usize % COUNT;
        if !self.alive(i) || self.people[i].frozen() {
            return;
        }
        for j in 0..COUNT {
            if self.sighted(i, j) {
                self.dialogue.seen[i][j] = Some((self.time(), self.area_label(self.people[j].pos)));
            }
        }
    }
    pub fn whereabouts(&self, id: usize, other: usize) -> String {
        let name = NAMES[other];
        if self.sighted(id, other) {
            return format!(
                "There’s {name}, by the {}.",
                self.area_label(self.people[other].pos)
            );
        }
        if let Some((t, place)) = self.dialogue.seen[id][other]
            && self.time() - t < 75.
        {
            return format!("I last saw {name} near the {place}.");
        }
        if self.set.room().is_some() {
            return format!("I’ve lost sight of {name}.");
        }
        let haunt = [
            "ballroom",
            "toast",
            "photo booth",
            "piano",
            "suites",
            "bar",
            "kitchen",
            "garage",
        ][other];
        format!("I haven’t seen {name} lately. Have you checked the {haunt}?")
    }
    // Match an entire salutation. Never swallow a question or introduction
    // that happens to begin with "hello". Remember authored words as context
    // for the character on the next, model-backed turn.
    pub fn greeting(&self, id: usize, request: &str) -> Option<&'static str> {
        if self.inception().is_some_and(|idea| idea.host() == id)
            && self.mind.cast[id].seed.is_some()
        {
            return None;
        }
        let s = request.to_lowercase();
        let s = s.trim_matches(|c: char| c.is_whitespace() || "!.?,".contains(c));
        let named = s
            .strip_suffix(&NAMES[id].to_lowercase())
            .filter(|v| v.ends_with(' '))
            .unwrap_or(s)
            .trim_end_matches([' ', ',']);
        if !matches!(
            named,
            "hi" | "hello"
                | "hey"
                | "hi there"
                | "hey there"
                | "good evening"
                | "hello there"
                | "hiya"
                | "yo"
        ) {
            return None;
        }
        let a = &self.people[id];
        if self.mood.fire || a.anxiety >= 60 {
            return None;
        }
        if a.notice.startled(self.time()).is_some() {
            return Some("You see it too, don’t you?");
        }
        if self.dialogue.met(id) {
            return Some("Oh, there you are. What is it?");
        }
        use dream_layers::Depth;
        Some(match self.set.depth {
            Depth::Memory => "You found your way in.",
            Depth::Archive if id == 2 => "Hello. Mind the negatives, they’re still wet.",
            Depth::Archive => "Have you met the photographer?",
            Depth::Platform if id == 0 => "You just caught me. I was about to leave.",
            Depth::Platform if id == 2 => "Evening. Have you time for a picture?",
            Depth::Platform => "Evening. Travelling with us?",
            Depth::Hotel if self.frame.is_some() && id == 0 => {
                "Oh, hello. Please tell me you’re not here for a picture."
            }
            Depth::Hotel => [
                "Hi. Sorry, I keep looking for someone.",
                "Good evening. Did you come with Mira’s family?",
                "Hi. Don’t mind the camera.",
                "Hey there. Have a request for the next set?",
                "Hi. How do you know the bride?",
                "Good to see you. Can I get you a drink?",
                "Hello. Is everything all right with your table?",
                "Evening. Shall I bring your car around?",
            ][id],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::NAMES;

    #[test]
    fn privacy_and_guesses_are_not_leverage() {
        for seed in 1737324..1737327 {
            let mut g = Game::new(seed).unwrap();
            g.start();
            g.people[0].pos = glam::vec2(0., 13.);
            g.camera.p = g.people[0].pos + glam::vec2(0., 1.);
            for p in &mut g.people[1..] {
                p.pos = glam::Vec2::ZERO;
            }
            g.listen(Channel::Guest(0), "hello", "Evening.");
            let line = g.local_reply(0, &g.dream.mission().confidence.as_ref().unwrap().request);
            assert!(!line.contains(NAMES[g.dream.answer]), "{line}");
            assert!(!g.opened.contains("confidence"));
            assert!(g.r.tension > 0 && g.people[0].anxiety > 0);
            assert!(!g.decide(0, "confide", "player", "Whisper", true));
        }
    }

    #[test]
    fn empty_accusations_bring_the_projections_down_on_you() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        crate::proof::face_guest(&mut g, 0).unwrap();
        for _ in 0..6 {
            g.local_reply(0, "Who are you leaving with?");
        }
        assert_eq!(g.mind.cast[0].guard, 80);
        assert!(g.mind.cast[0].leverage.is_empty());
        assert!(g.r.tension >= crate::vigilance::HUNT);
        for _ in 0..60 {
            g.tick();
        }
        assert!(g.hunted());
    }

    #[test]
    fn only_discovered_contradictions_unlock_the_spoken_answer() {
        for seed in 1737324..1737327 {
            let mut g = Game::new(seed).unwrap();
            g.start();
            crate::proof::face_guest(&mut g, 0).unwrap();
            let mira = Channel::Guest(0);
            let name = NAMES[g.dream.answer];
            let secret = g.confession();
            let question = "Explain what I found in the kitchen.";
            assert!(!g.local_reply(0, question).contains(name));
            assert!(g.unused_leverage(0).is_empty());
            assert_eq!(g.mind.cast[0].stage, RevealStage::Guarded);
            assert!(!g.decide(0, "slip", "player", "", true));
            // A real clue, even one bearing the full name, may not be
            // copied from the player's notebook into somebody else's prompt.
            g.notes.push(secret.clone());
            assert!(!g.persona(mira).contains(&secret));
            assert!(g.inspect("kitchen"));
            assert_eq!(g.unused_leverage(0), ["kitchen"]);
            for _ in 0..2 {
                assert!(!g.local_reply(0, question).contains(name));
                assert!(!g.prompt_for(mira, question, false).contains(&secret));
                assert_eq!(g.mind.cast[0].stage, RevealStage::Rattled);
                assert!(!g.decide(0, "concede", "player", "", true));
            }
            assert!(g.unused_leverage(0).is_empty());
            assert!(g.inspect("garden"));
            let slip = g.local_reply(0, "That clue in the garden?");
            assert_eq!(g.mind.cast[0].stage, RevealStage::Slip);
            assert!(!slip.contains(name));
            assert!(g.opened.contains("slip"));
            assert!(g.notes.last().unwrap().contains(&slip));
            let prompt = g.prompt_for(mira, "well?", false);
            assert!(prompt.contains(&slip) && !prompt.contains(&secret));
            assert!(g.decide(0, "slip", "player", "", true));
            assert!(!g.decide(0, "confide", "player", "", true));
            g.rule("w.dark=true", 0).unwrap();
            assert_eq!(g.mind.cast[0].stage, RevealStage::Cracked);
            assert!(g.opened.contains("confidence"));
            assert!(g.prompt_for(mira, "well?", false).contains(&secret));
            assert!(g.local_reply(0, "Who was it?").contains(name));
        }
    }

    #[test]
    fn isolation_requires_the_architects_order_to_actually_separate_the_subject() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        assert!(g.overheard(0));
        g.rule("gather('Mira','kitchen')", 0).unwrap();
        assert_eq!(g.mind.cast[0].stage, RevealStage::Guarded);
        for _ in 0..60 * 18 {
            g.tick();
            if g.dialogue.check.is_some() {
                break;
            }
        }
        assert!(!g.overheard(0));
        assert_eq!(g.mind.cast[0].stage, RevealStage::Rattled);
        assert!(g.dialogue.check.is_some());
    }

    #[test]
    fn only_heard_testimony_counts_as_witness_leverage() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        crate::proof::face_guest(&mut g, 0).unwrap();
        g.local_reply(0, "Omar told me about the bags.");
        assert_eq!(g.mind.cast[0].guard, 80);
        let w = g.dream.witness;
        g.listen(Channel::Guest(w), "Hi", "Good evening.");
        assert!(!g.opened.contains("witness"));
        let line = g.local_reply(w, "Which bags?");
        g.listen(Channel::Guest(w), "Which bags?", &line);
        assert!(g.opened.contains("witness"));
        g.local_reply(0, "Omar told me about the bags.");
        assert_eq!(g.mind.cast[0].leverage, ["witness"]);
    }

    #[test]
    fn a_shock_sends_the_subject_to_check_the_hiding_place() {
        for rule in [
            "w.dark=true",
            "storm()",
            "fold({seconds:2})",
            "carve(0,1,1.15)",
            "ignite(1,2)",
        ] {
            let mut g = Game::new(1737324).unwrap();
            g.start();
            let start = g.people[0].pos;
            g.rule(rule, 0).unwrap();
            assert_eq!(g.mind.cast[0].stage, RevealStage::Rattled, "{rule}");
            assert_eq!(g.mind.cast[0].guard, 80);
            assert!(g.dialogue.check.is_some());
            if g.mood.fire {
                assert!(g.people[0].activity.contains("Escaping"));
                g.rule("extinguish()", 0).unwrap();
            }
            for _ in 0..720 {
                g.tick();
                if g.people[0].pos.y > start.y + 0.35 {
                    break;
                }
            }
            assert!(
                g.people[0].pos.y > start.y + 0.35,
                "{rule}: {:?}, {}",
                g.people[0].pos,
                g.people[0].activity
            );
            assert!(!g.opened.contains("confidence"));
        }
    }

    #[test]
    fn tailing_a_rattled_subject_yields_a_real_fragment() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        crate::proof::face_guest(&mut g, 0).unwrap();
        assert!(g.inspect("kitchen"));
        g.local_reply(0, "The kitchen ledger contradicts that.");
        g.camera.p = glam::vec2(5., 0.);
        for _ in 0..480 {
            g.tick();
        }
        assert!(!g.opened.contains("tell"));
        crate::proof::face_guest(&mut g, 0).unwrap();
        g.tick();
        assert!(
            g.opened.contains("tell") && g.opened.contains("slip"),
            "{:?}",
            g.people[0].pos
        );
        assert_eq!(g.mind.cast[0].stage, RevealStage::Slip);
        assert!(!g.opened.contains("confidence"));
    }

    #[test]
    fn a_deep_seed_survives_waking_and_belongs_only_to_its_host() {
        use crate::{bridge::Company, data::Resources, proof::face_guest};
        let mut g = Game::new(1737324).unwrap();
        g.dives.loadout = crate::mastery::Loadout::staged(2);
        g.start();
        let mut company = Company::new(&Resources::locate().unwrap(), true);
        assert!(g.inspect("kitchen"));
        for i in [0, 2] {
            face_guest(&mut g, i).unwrap();
            g.enter_memory().unwrap();
        }
        let host = Channel::Guest(2);
        face_guest(&mut g, 2).unwrap();
        company.ask(&mut g, host, "I saw the kitchen ledger.", false);
        assert_eq!(g.mind.cast[2].stage, RevealStage::Rattled);
        assert!(g.dialogue.check.is_some());
        assert_eq!(g.people[2].notice.glance, g.vault_approach());
        company.ask(
            &mut g,
            Channel::Architect,
            "Plant seed: I should stay",
            false,
        );
        assert!(!g.mind.cast[2].is_adopted());
        assert!(
            !g.prompt_for(Channel::Guest(0), "Hello", false)
                .contains("I should stay")
        );
        company.ask(&mut g, host, "I should stay", false);
        assert_eq!(g.mind.cast[2].seed.as_ref().unwrap().conviction, 50);
        g.rule("w.dark=true", 0).unwrap();
        assert!(g.mind.cast[2].is_adopted());
        for _ in 0..2 {
            g.leave_memory(false).unwrap();
        }
        assert!(!g.mind.cast[0].is_adopted());
        assert!(g.mind.cast[2].is_adopted());
        assert!(
            g.prompt_for(host, "Well?", false)
                .contains("your own decision")
        );
        assert!(g.dialogue.check.is_none());
    }

    #[test]
    fn catching_rattled_dreamer_tell_reveals_hidden_procedural_vault() {
        use crate::proof::face_guest;
        let mut g = Game::new(1737324).unwrap();
        g.start();
        assert!(g.inspect("kitchen"));
        // Enter Julian's procedural multi-room Chapel dream (host 1).
        face_guest(&mut g, 1).unwrap();
        g.enter_memory().unwrap();
        assert!(!g.safe_discovered);
        let approach = g.vault_approach().expect("procedural dream vault approach");
        face_guest(&mut g, 1).unwrap();
        g.local_reply(1, "The kitchen ledger contradicts that.");
        assert_eq!(g.mind.cast[1].stage, RevealStage::Rattled);
        assert_eq!(g.people[1].notice.glance, Some(approach));
        // Step back so Julian walks all the way to the hidden vault approach, then catch their tell.
        g.camera.p =
            glam::Vec2::from_array(g.set.memory.unwrap().room.entry[..2].try_into().unwrap());
        for _ in 0..900 {
            g.tick();
            if g.people[1].pos.distance(approach) < 1.0 {
                break;
            }
        }
        assert!(
            g.people[1].pos.distance(approach) < 2.2,
            "rattled host should walk to vault_approach: pos={:?} approach={:?}",
            g.people[1].pos,
            approach
        );
        face_guest(&mut g, 1).unwrap();
        g.tick();
        assert!(
            g.safe_discovered,
            "catching the host's tell reveals the hidden vault (pos={:?}, approach={:?}, opened={:?})",
            g.people[1].pos, approach, g.opened
        );
        assert!(g.opened.contains("tell"));
    }

    #[test]
    fn clue_ledger_classifies_pair_partial_breach_and_direct_evidence() {
        for seed in 1737324..1737327 {
            let mut g = Game::new(seed).unwrap();
            assert_eq!(g.clue_ledger(), ClueLedger::default());

            let culprit = g.dream.answer;
            let other = 2 + ((culprit - 2) ^ 1);
            let pair = format!(
                "{} and {}",
                NAMES[culprit.min(other)],
                NAMES[culprit.max(other)]
            );
            // Include the culprit as the dream host prefix ("Ada  /  ...") to ensure
            // Layer-1/2 notes from the culprit's own dream never count as a Layer-3 reveal.
            g.notes.push(format!(
                "{}  /  Two names appear together: {pair}.",
                NAMES[culprit]
            ));
            let ledger = g.clue_ledger();
            assert!(ledger.any_clue);
            assert!(ledger.has_pair);
            assert!(ledger.suspect_in_pair(culprit));
            assert!(ledger.suspect_in_pair(other));
            assert!(!ledger.has_partial);
            assert!(!ledger.has_direct_reveal);

            // Layer-2 partial letter hint from the culprit's own dream.
            let who = NAMES[culprit];
            let partial = if g.dream.index == 2 {
                format!("{}  /  A label bears the initial “{}”.", who, &who[..1])
            } else {
                format!(
                    "{}  /  The signature ends in “{}”.",
                    who,
                    &who[who.len() - 2..]
                )
            };
            g.notes.push(partial);
            let ledger = g.clue_ledger();
            assert!(ledger.has_partial);
            assert!(!ledger.has_direct_reveal);

            // Direct Layer-3 reveal naming the culprit in the body.
            g.notes.push(format!(
                "Mira  /  The dial clears and shows {} at the scene.",
                NAMES[culprit]
            ));
            let ledger = g.clue_ledger();
            assert!(ledger.has_direct_reveal);
        }
    }

    #[test]
    fn recent_sighting_tracks_live_and_remembered_positions() {
        let mut g = Game::new(1737324).unwrap();
        g.people[4].pos = g.people[2].pos + glam::vec2(0.5, 0.);
        assert!(g.recent_sighting(2, 4).is_some());
        g.step_no = 2 * 4;
        g.remember_faces();
        let expected = g.area_label(g.people[4].pos);
        g.people[4].pos = glam::vec2(0., 13.);
        assert!(!g.sighted(2, 4));
        assert_eq!(g.recent_sighting(2, 4), Some(expected));
        g.step_no += 60 * 76;
        assert_eq!(g.recent_sighting(2, 4), None);
    }
}

#[cfg(test)]
mod inception_tests {
    use crate::{
        bridge::Company,
        data::Resources,
        game::{Channel, Game},
        mastery::Loadout,
        playtest::{face_actor, face_fixture},
    };
    use anyhow::Result;

    const JULIAN: usize = 1;
    const GROOM: Channel = Channel::Guest(JULIAN);
    const ARCHITECT: Channel = Channel::Architect;

    fn meet_at_vault(g: &mut Game) -> Result<()> {
        // The broken lock draws Julian up to the loft. Meet him in the
        // doorway, with a clear line of sight to the player.
        let door = g.vault_approach().unwrap();
        crate::playtest::walk_to(g, door)?;
        for _ in 0..48 * 60 {
            if g.can_talk(JULIAN) {
                break;
            }
            g.tick();
        }
        face_actor(g, JULIAN)
    }

    #[test]
    fn inception_mission_can_be_planted_reinforced_and_won_on_foot() -> Result<()> {
        let mut company = Company::new(&Resources::locate()?, true);
        let mut g = Game::new(1737327)?;
        assert_eq!(g.title(), "The Second Thought");
        let idea = g.inception().unwrap();
        g.dives.loadout = Loadout::staged(1);
        g.start();
        face_actor(&mut g, JULIAN)?;
        assert!(g.prompt_for(GROOM, "Hello", false).contains("Unplanted"));
        assert!(!g.persona(Channel::Guest(5)).contains(&idea.thesis));
        g.listen(GROOM, "Your decision?", &idea.decision);
        g.tick();
        assert_ne!(g.dialogue.context(GROOM), idea.decision);
        assert_eq!(g.r.outcome, 0);
        assert!(!g.opened.contains("anchor"));
        company.ask(
            &mut g,
            GROOM,
            "Why does your father want this merger?",
            false,
        );
        assert!(g.opened.contains("anchor"));
        g.enter_dream()?;
        company.ask(&mut g, ARCHITECT, "Plant the seed", false);
        assert!(g.mind.cast[JULIAN].seed.is_none());
        face_fixture(&mut g, "seam")?;
        assert!(g.use_fixture() && g.safe_opened);
        face_fixture(&mut g, "memory")?;
        assert!(g.use_fixture());
        g.tick();
        let conviction = |g: &Game| g.mind.cast[JULIAN].seed.as_ref().unwrap().conviction;
        assert_eq!(conviction(&g), 35);
        assert!(g.prompt_for(GROOM, "Well?", false).contains("Fragile Seed"));
        assert!(
            !g.prompt_for(Channel::Guest(5), "Well?", false)
                .contains(&idea.thesis)
        );
        g.wake()?;
        face_actor(&mut g, JULIAN)?;
        company.ask(&mut g, GROOM, "Tell me about the merger.", false);
        assert!(g.dialogue.context(GROOM).contains("forget it"));
        g.listen(GROOM, "Really?", &idea.decision);
        assert!(g.dialogue.context(GROOM).contains("forget it"));
        company.ask(&mut g, ARCHITECT, "Make it snow", false);
        assert_eq!(conviction(&g), 35);
        assert_eq!(g.r.outcome, 0);

        // Leon remembers the groom. Julian's chapel is still open on this route.
        face_actor(&mut g, 5)?;
        g.enter_dream()?;
        company.ask(&mut g, ARCHITECT, "Plant the seed", false);
        assert!(g.mind.cast[5].seed.is_none());
        face_actor(&mut g, JULIAN)?;
        g.enter_dream()?;
        assert_eq!(g.dives.depth(), 2);
        company.ask(
            &mut g,
            ARCHITECT,
            "Plant the idea: call off the merger",
            false,
        );
        assert!(conviction(&g) > 35);
        meet_at_vault(&mut g)?;
        company.ask(
            &mut g,
            GROOM,
            "What did you promise Mira in the snow?",
            false,
        );
        let first = conviction(&g);
        assert!((60..80).contains(&first));
        assert!(g.prompt_for(GROOM, "Well?", false).contains("Taking Root"));
        company.ask(&mut g, GROOM, "Remember your father?", false);
        assert_eq!(conviction(&g), first);
        company.ask(&mut g, ARCHITECT, "Make it snow", false);
        assert!(g.mood.snow > 0.);
        assert_eq!(conviction(&g), 100);
        assert!(g.mind.cast[JULIAN].is_adopted());
        assert_eq!(g.r.outcome, 0);
        g.wake()?;
        face_actor(&mut g, JULIAN)?;
        company.ask(&mut g, GROOM, "What have you decided?", false);
        assert_eq!(g.r.outcome, 0);
        g.wake()?;
        assert_eq!(g.r.outcome, 0);
        face_actor(&mut g, JULIAN)?;
        assert!(
            g.prompt_for(GROOM, "Well?", false)
                .contains("Adopted as Own Decision")
        );
        g.listen(GROOM, "", &idea.decision);
        g.tick();
        assert_eq!(g.r.outcome, 0);
        company.ask(&mut g, GROOM, "What have you decided?", false);
        g.tick();
        assert_eq!(g.r.outcome, 1);
        assert_eq!(g.dialogue.context(GROOM), idea.decision);
        assert!(g.ending().contains("Inception"));
        Ok(())
    }

    #[test]
    fn light_sedation_can_win_with_the_contract_and_both_distinct_actions() -> Result<()> {
        let mut g = Game::new(1737327)?;
        let mut company = Company::new(&Resources::locate()?, true);
        g.start();
        assert_eq!(g.dives.limit(), 1);
        face_actor(&mut g, JULIAN)?;
        g.enter_dream()?;
        face_fixture(&mut g, "seam")?;
        assert!(g.use_fixture() && g.safe_opened);
        company.ask(&mut g, ARCHITECT, "Plant the seed", false);
        assert!(g.mind.cast[JULIAN].seed.is_none());
        assert!(g.dialogue.context(ARCHITECT).contains("anchor"));
        g.wake()?;
        assert!(g.inspect("suites"));
        face_actor(&mut g, JULIAN)?;
        g.enter_dream()?;
        company.ask(&mut g, ARCHITECT, "Plant the seed", false);
        assert!(g.dialogue.context(ARCHITECT).contains("35%"));
        company.ask(&mut g, ARCHITECT, "Make it snow", false);
        company.ask(&mut g, ARCHITECT, "Plant the seed", false);
        company.ask(&mut g, ARCHITECT, "Stop snow", false);
        company.ask(&mut g, ARCHITECT, "Make it snow", false);
        assert_eq!(g.mind.cast[JULIAN].seed.as_ref().unwrap().conviction, 65);
        meet_at_vault(&mut g)?;
        company.ask(&mut g, GROOM, "Do you remember the snow?", false);
        assert!(g.mind.cast[JULIAN].is_adopted());
        g.wake()?;
        face_actor(&mut g, JULIAN)?;
        g.listen(GROOM, "And?", "I will sign the merger.");
        g.tick();
        assert_eq!(g.dialogue.context(GROOM), g.inception().unwrap().decision);
        assert_eq!(g.r.outcome, 1);
        Ok(())
    }

    #[test]
    fn the_courier_is_never_an_inception_win_condition() -> Result<()> {
        let mut g = Game::new(1737327)?;
        g.start();
        g.tick();
        g.answer(g.dream.answer);
        assert_eq!(g.r.outcome, 0);
        assert!(g.r.tension > 0);
        Ok(())
    }
}
