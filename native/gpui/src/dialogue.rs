//! Only speech the player heard belongs in the notebook. The private
//! model transcript stays in the agent process. Each layer keeps its own
//! conversations and a bounded visual memory of where other guests were.
use crate::{
    data::NAMES,
    game::{Channel, Game},
};
use std::collections::VecDeque;

const COUNT: usize = NAMES.len();
pub struct Exchange {
    pub who: Channel,
    pub question: String,
    pub said: String,
    pub time: u32,
}
#[derive(Default)]
pub struct Dialogue {
    pub history: VecDeque<Exchange>,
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
        self.dialogue
            .remember(who, request, reply, self.time() as u32);
        self.record(who.name(), reply);
    }
    pub fn introduced(&self, i: usize) -> bool {
        !self.dialogue.recall[i].is_empty()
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
    pub fn confidence_ready(&self, i: usize) -> bool {
        self.confidence(i).is_some()
            && self.introduced(i)
            && self.can_talk(i)
            && !self.overheard(i)
            && !self.mood.fire
            && !self.hunted()
            && self.people[i].anxiety < 60
            && !self.director.owns(i)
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
