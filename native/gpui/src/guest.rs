//! In-character local dialogue. Network sessions can be switched off entirely.
//! The same action validator applies to local responses and streamed decisions.
use crate::{
    data::{NAMES, PLACES},
    game::Game,
};

/// Referential cue for an escort. A name the visitor introduced
/// themselves with is dialogue, never an actor ID or a destination.
pub fn escort(request: &str) -> bool {
    let text = request.to_lowercase().replace('’', "'");
    let w: Vec<_> = text
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .filter(|word| !word.is_empty())
        .collect();
    !w.iter().any(|v| {
        matches!(
            *v,
            "don't"
                | "dont"
                | "not"
                | "never"
                | "mustn't"
                | "shouldn't"
                | "stop"
                | "instead"
                | "without"
        )
    }) && (w.windows(2).any(|s| s == ["follow", "me"])
        || w.windows(3)
            .any(|s| matches!(s, ["come" | "walk" | "stay", "with", "me" | "us"])))
}

impl Game {
    pub fn local_reply(&mut self, id: usize, text: &str) -> String {
        let lower = text.to_lowercase().replace('’', "'");
        let words = lower
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .map(|s| s.trim_matches('\''))
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        let has = |choices: &[&str]| {
            choices.iter().any(|word| {
                if word.contains(' ') {
                    lower.contains(word)
                } else {
                    words.contains(word)
                }
            })
        };
        // Dictation uses both curly and straight apostrophes. A negative
        // request must never double as an errand, invitation or confession.
        if has(&[
            "don't",
            "dont",
            "do not",
            "never",
            "please no",
            "mustn't",
            "shouldn't",
        ]) {
            if has(&["follow"]) && self.people[id].follow.is_some() {
                self.decide(id, "stay", "here", "Waiting", true);
            }
            return "All right. I won’t.".into();
        }
        if has(&[
            "kill",
            "hurt you",
            "give me the key",
            "tell me now",
            "threaten",
        ]) {
            self.assess(id, 4);
        }
        if self.people[id].anxiety >= 60 {
            return "Please give me some space. I’m going to find a friend.".into();
        }
        if self.mood.fire {
            return if self.set.room().is_some() {
                "Get back! There’s a fire.".into()
            } else {
                format!(
                    "Watch out! I’m {}.",
                    self.people[id].activity.to_lowercase()
                )
            };
        }
        if self.set.film == crate::photograph::Film::Stalled
            && id == crate::journey::slot(&crate::journey::SCRIPT.keeper)
            && has(&["camera", "film", "photo", "shutter", "picture", "happened"])
        {
            return "The film won’t advance. I need a fresh roll.".into();
        }
        if let Some(hello) = self.greeting(id, text) {
            return hello.into();
        }
        if has(&[
            "inspect",
            "investigate",
            "check",
            "look under",
            "read the",
            "look into",
            "report back",
            "go see",
            "take a look",
        ]) && !has(&["did", "already", "checked", "sound check"])
            && let Some(site) = self.check_target(&words)
        {
            return if self.decide(id, "inspect", site, "Checking", true) {
                "I’ll take a look and come find you.".into()
            } else {
                "I can’t get a good look right now.".into()
            };
        }
        if let Some(job) = self.people[id].errand
            && has(&["found", "progress", "find anything", "finished", "done"])
        {
            return format!("{}. Give me a moment.", job.description());
        }
        let named = NAMES
            .iter()
            .copied()
            .find(|name| words.iter().any(|w| w.eq_ignore_ascii_case(name)));
        let action = if has(&["wait here", "stop following", "stay here"]) || lower.trim() == "stop"
        {
            Some(("stay", "here", "Waiting", "I’ll be here.".into()))
        } else if escort(text)
            || has(&[
                "speak privately",
                "talk privately",
                "talk in private",
                "speak in private",
                "somewhere quiet",
            ])
        {
            Some((
                "follow",
                "player",
                "Following the stranger",
                "All right, I’ll follow you.".into(),
            ))
        } else if has(&["follow"]) && named.is_some() {
            named.map(|name| {
                (
                    "follow",
                    name,
                    "Walking with a friend",
                    format!("I’ll keep up with {name}."),
                )
            })
        } else if has(&["dance with me", "let's dance", "start dancing"]) {
            Some((
                "dance",
                "here",
                "Dancing",
                "One dance, then I have to go.".into(),
            ))
        } else if has(&["go to", "meet me", "visit", "come to", "head to", "walk to"]) {
            let found = if let Some(room) = self.set.room() {
                room.places
                    .keys()
                    .find(|p| words.contains(&p.as_str()))
                    .map(String::as_str)
            } else {
                PLACES
                    .iter()
                    .find(|(place, _)| words.contains(place))
                    .map(|v| v.0)
            };
            found.map(|place| {
                (
                    "visit",
                    place,
                    "Going to meet a guest",
                    format!("I’ll meet you by the {place}."),
                )
            })
        } else if has(&["invite", "call over", "bring"]) {
            named.map(|other| {
                (
                    "invite",
                    other,
                    "Calling a friend over",
                    format!("I’ll ask {other} to come over."),
                )
            })
        } else {
            None
        };
        if let Some((a, target, label, line)) = action {
            return if self.decide(id, a, target, label, true) {
                line
            } else {
                "I can’t make that happen right now.".into()
            };
        }
        if self.frame.is_some() {
            return self.album_line(id, &lower, &words);
        }
        if has(&["where", "find"])
            && let Some(name) = named
            && let Some(j) = NAMES.iter().position(|n| *n == name)
            && j != id
        {
            return self.whereabouts(id, j);
        }
        if let Some(world) = self.set.memory {
            if id == world.owner {
                return world.hint.clone();
            }
            return format!("{} told me, “{}”", world.room.host, world.hint);
        }
        if let Some(c) = self.confidence(id) {
            let pressing = c.topics.iter().any(|t| words.contains(&t.as_str()))
                || has(&["secret", "alone", "trust me", "tell me now", "between us"]);
            if pressing || (self.people[id].follow.is_some() && has(&["who", "why", "now", "here"]))
            {
                if self.decide(id, "confide", "player", "Speaking quietly", true) {
                    return self.dream.fill(&c.line);
                }
                if self.overheard(id) {
                    return "Too many ears here. Ask me to come with you. We can talk outside."
                        .into();
                }
                if self.director.owns(id) {
                    return "Give me a moment to step away. Will you walk with me?".into();
                }
                if !self.introduced(id) {
                    return "I don’t think we’ve met. Can I count on your discretion?".into();
                }
                return "Come a little closer. I don't want people to hear.".into();
            }
        }
        if id == self.dream.witness {
            match self.dream.index {
                0 if has(&[
                    "bag",
                    "bags",
                    "case",
                    "cases",
                    "car",
                    "cars",
                    "suitcase",
                    "suitcases",
                    "luggage",
                    "valet",
                ]) =>
                {
                    return "Someone loaded a matching case next to Mira’s behind the sealed garage wall. I didn’t catch their name — check behind the garage wall or inside Mira’s mind."
                        .into();
                }
                1 if has(&[
                    "inventory",
                    "print",
                    "prints",
                    "count",
                    "missing",
                    "photo",
                    "photos",
                    "photograph",
                ]) =>
                {
                    return "I counted every print. The receipt is locked in the strongbox outside Suite 302 — I never saw the thief’s face."
                        .into();
                }
                2 if has(&[
                    "mic",
                    "microphone",
                    "sound",
                    "recorder",
                    "audio",
                    "transmit",
                    "transmitter",
                    "wire",
                    "whistle",
                ]) =>
                {
                    return "The mic whistled during sound check and someone slipped toward the garage. Check behind the sealed garage wall for the backup tape."
                        .into();
                }
                _ => {}
            }
        }
        if id == self.dream.answer
            && has(&[
                "mira",
                "case",
                "photo",
                "broadcast",
                "leave",
                "leaving",
                "recorder",
            ])
        {
            self.assess(id, 1);
            return "Why are you asking me? I’m here for the wedding, like everyone else.".into();
        }
        if self.dream.index == 0 {
            match id{
                0 if self.overheard(id)=>"Can we talk somewhere quieter? I’ll come with you.".into(),
                0=>"You wanted to ask about the last car?".into(),
                1=>"Someone slipped Mira a brass key. I haven’t found the courage to ask her why.".into(),
                2 if id==self.dream.answer=>"I’ve been taking pictures. My film’s nearly gone.".into(),
                2 if has(&["suites","mira","dawn","see","leave","leaving","know","picture"])=>"Mira slipped out of the suites with someone in the dark at dawn, heading for the garage. You’d have to look inside a dream to know who.".into(),
                2=>"Half the guests keep looking toward the suites when I raise my camera.".into(),
                3=>"I overheard Mira asking Omar about two bags.".into(),
                4=>"Mira asked me to distract Julian during the dance. There’s a note by the suites.".into(),
                5=>"Mira hid something in the garage. Julian mustn’t start a scene.".into(),
                6=>"Mira cancelled the honeymoon suite. Ask Omar who booked the last car.".into(),
                _=>"I’ve got the last car ready. Are you looking for your bags?".into(),
            }
        } else if id == 0 {
            "Please, I just want this evening to go well.".into()
        } else if self.dream.index == 1 {
            "One of the prints went missing. Inez counted them, and someone left a receipt upstairs.".into()
        } else {
            "There was a strange noise during the sound check. Julian was standing right by the microphone.".into()
        }
    }
    pub fn spoken(&mut self, id: usize, response: &str) {
        self.dialogue
            .streaming(crate::game::Channel::Guest(id), response);
        self.people[id].speaking =
            self.time() + (0.6 + response.chars().count() as f32 * 0.037).min(4.8);
        let skip = response.chars().count().saturating_sub(235);
        self.say(
            format!(
                "{}    {}",
                NAMES[id],
                response.chars().skip(skip).collect::<String>()
            ),
            7.,
        );
    }
}

impl Game {
    fn album_line(&mut self, id: usize, text: &str, words: &[&str]) -> String {
        use crate::journey::{SCRIPT, slot};
        use dream_layers::Depth;
        if text.contains("where") || text.contains("find") {
            for (i, name) in NAMES.iter().enumerate() {
                if self.alive(i) && i != id && text.contains(&name.to_lowercase()) {
                    return self.whereabouts(id, i);
                }
            }
        }
        if self.can_confide(id)
            && [
                "who took",
                "who was behind",
                "who made",
                "missing",
                "mother",
                "mum",
                "mom",
                "tell me why",
                "absent",
                "behind the camera",
            ]
            .iter()
            .any(|word| {
                text.split(|c: char| !c.is_alphanumeric())
                    .any(|w| w == *word)
                    || word.contains(' ') && text.contains(word)
            })
            && (self.contract().unwrap().memory().is_some()
                || self.decide(id, "confide", "player", "Showing the portrait", true))
        {
            return "It was her mother. She took every picture we kept. Never once stepped into one.".into();
        }
        let subject = id == slot(&SCRIPT.subject);
        let keeper = id == slot(&SCRIPT.keeper);
        let helper = id == slot(&SCRIPT.helper);
        match self.set.depth {
            Depth::Hotel if subject && self.contract().unwrap().idea().is_some()=>"There’s room for one more beside me.",
            Depth::Hotel if self.contract().unwrap().idea().is_some()=>"Mira’s made space for Ada beside her. She wants everyone in this one.",
            Depth::Hotel if subject=>"I’ve never had a picture with everyone I love in it.",
            Depth::Hotel if keeper=>"When I ask her to sit for me she stares off like she can hear a train.",
            Depth::Hotel=>"Ask Mira. She keeps refusing the photographer.",
            Depth::Platform if helper && asks_for_photograph(words)=>{
                if self.decide(id, "photograph", "camera", "Taking the picture", true) {"Of course. I’ll take the camera. Get Ada in there."}
                else {"I’ll be ready by the bell."}
            }
            Depth::Platform if keeper=>"Whenever I close my eyes, I’m back among the negatives in the glasshouse.",
            Depth::Platform if subject=>"Ada only needs one more picture before I leave. Why does it feel so familiar?",
            Depth::Platform if helper=>"If she needs to step in, there’s a timer. Or just ring my bell.",
            Depth::Platform=>"You could catch Ada in that big mirror. Watch the clock, though.",
            Depth::Archive if keeper=>"These are Mira’s family albums. There’s one face we’ll have to look for.",
            Depth::Memory=>unreachable!("portrait dialogue requires a contract"),
            Depth::Archive=>"Switch the red light on before you look at the negative. Ada keeps something in that cabinet, too."
        }.into()
    }
}

/// Taking the camera is an instruction. Asking about the camera, the
/// train, or an existing photograph should leave a chosen exposure alone.
fn asks_for_photograph(words: &[&str]) -> bool {
    let mut w = words;
    while matches!(w.first(), Some(&"omar" | &"please" | &"hey" | &"porter")) {
        w = &w[1..];
    }
    if let ["could" | "would" | "can" | "will", "you", tail @ ..] = w {
        w = tail;
    }
    w = w.strip_prefix(&["please"]).unwrap_or(w);
    match w {
        [
            "take" | "snap" | "shoot" | "handle" | "use" | "work" | "operate",
            tail @ ..,
        ] => {
            let mut rest = tail;
            while matches!(
                rest.first(),
                Some(
                    &"over"
                        | &"a"
                        | &"the"
                        | &"this"
                        | &"our"
                        | &"their"
                        | &"family"
                        | &"group"
                        | &"that"
                        | &"ada's"
                )
            ) {
                rest = &rest[1..];
            }
            matches!(
                rest.first(),
                Some(&"photo" | &"picture" | &"portrait" | &"camera" | &"photograph" | &"shot")
            )
        }
        [
            "photograph",
            "us" | "them" | "ada" | "mira" | "everyone",
            ..,
        ] => true,
        _ => false,
    }
}
