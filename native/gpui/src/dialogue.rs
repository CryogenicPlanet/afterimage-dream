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
impl Game {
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
