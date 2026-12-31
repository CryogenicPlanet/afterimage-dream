//! In-character local dialogue. Network sessions can be switched off entirely.
//! The same action validator applies to local responses and streamed decisions.
use crate::{
    data::{NAMES, PLACES},
    dialogue::ClueLedger,
    game::Game,
    memory::World,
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
        let matches_name = |name: &str| {
            words.iter().any(|w| {
                let stem = w.strip_suffix("'s").unwrap_or(w);
                stem.eq_ignore_ascii_case(name)
            })
        };
        let named = NAMES.iter().copied().find(|name| matches_name(name));
        let mentioned_self = id < NAMES.len() && matches_name(NAMES[id]);
        let other_named = NAMES
            .iter()
            .enumerate()
            .find(|&(j, name)| j != id && matches_name(name))
            .map(|(j, _)| j);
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
            && let Some(j) = other_named
        {
            return self.whereabouts(id, j);
        }
        if let Some(world) = self.set.memory {
            if has(&[
                "dream",
                "dreaming",
                "sleep",
                "asleep",
                "mind",
                "subconscious",
                "safe",
                "vault",
                "secret",
                "memory",
                "memories",
                "keepsake",
                "crack",
                "open",
                "locked",
                "sealed",
                "evidence",
                "proof",
                "clue",
                "confess",
                "lying",
                "truth",
            ]) {
                return self.memory_safe_reply(id, world);
            }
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

        let ledger = self.clue_ledger();
        let direct_accuse = has(&[
            "was it you",
            "were you",
            "you did",
            "you took",
            "you hid",
            "you wired",
            "you planted",
            "confess",
            "admit",
            "lying",
            "liar",
            "guilty",
            "accuse",
            "caught",
            "exposed",
            "pair",
            "both of you",
            "two names",
        ]) || (has(&["did you"]) && !has(&["did you see", "did you hear"]));
        let mentions_pair = (2..=5).contains(&id)
            && other_named.is_some_and(|o| {
                (2..=5).contains(&o)
                    && (has(&["pair", "both", "two names", "together"])
                        || lower.contains(&format!(
                            "{} and {}",
                            NAMES[id].to_lowercase(),
                            NAMES[o].to_lowercase()
                        ))
                        || lower.contains(&format!(
                            "{} and {}",
                            NAMES[o].to_lowercase(),
                            NAMES[id].to_lowercase()
                        )))
            });
        let cross_cue = other_named.is_some()
            && has(&[
                "what about",
                "how about",
                "tell me about",
                "know about",
                "think of",
                "think about",
                "did you see",
                "have you seen",
                "saw",
                "suspect",
                "suspicious",
                "trust",
                "alibi",
                "hiding",
                "about",
            ]);
        if let Some(other) = other_named
            && cross_cue
            && !direct_accuse
            && !mentions_pair
        {
            return self.cross_question_reply(id, other);
        }

        let dream_word = has(&[
            "dream",
            "dreaming",
            "sleep",
            "asleep",
            "mind",
            "subconscious",
            "vault",
            "secret",
            "memory",
            "memories",
            "keepsake",
        ]);
        let evidence_cue = has(&[
            "evidence",
            "proof",
            "clue",
            "clues",
            "garage",
            "strongbox",
            "tag",
            "tags",
            "receipt",
            "tape",
            "cassette",
            "thief",
            "culprit",
            "accomplice",
            "initials",
            "initial",
            "signature",
            "key",
            "bag",
            "bags",
            "case",
            "cases",
            "suitcase",
            "print",
            "prints",
            "portrait",
            "negative",
            "photo",
            "photograph",
            "mic",
            "microphone",
            "recorder",
            "transmitter",
            "broadcast",
            "wired",
            "mira",
            "leave",
            "leaving",
        ]);
        let safe_confront = has(&["safe"])
            && !dream_word
            && (ledger.any_clue || has(&["cracked", "opened", "found", "saw"]));
        let self_confront = mentioned_self
            && !dream_word
            && (ledger.any_clue
                || has(&[
                    "who",
                    "why",
                    "know",
                    "truth",
                    "really",
                    "hiding",
                    "suspect",
                    "suspicious",
                ]));

        if (2..=5).contains(&id)
            && (direct_accuse || mentions_pair || evidence_cue || safe_confront || self_confront)
        {
            return self.confront_suspect(
                id,
                &ledger,
                mentions_pair || has(&["pair", "both", "two names"]),
            );
        }

        if dream_word || has(&["safe"]) {
            return self.dream_safe_hint(id);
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

fn keepsake_defense(id: usize) -> &'static str {
    match id {
        0 => "pocket watch",
        1 => "wedding rings",
        2 => "darkroom lens",
        3 => "piano strings",
        4 => "butterfly",
        5 => "chessboard",
        6 => "hourglass",
        _ => "steering wheel",
    }
}

fn culprit_tell(id: usize) -> &'static str {
    match id {
        2 => "Wait—why are you staring at my hands? My camera strap just slipped.",
        3 => "Stop watching my fingers—it’s just warm in here before the next set.",
        4 => "Why are you crowding me? I’m just trying not to spill my glass.",
        _ => "Ease off—my collar’s tight in this room, that’s all.",
    }
}

impl Game {
    fn dream_gated_lead(&self) -> &'static str {
        match self.dream.index {
            1 => "the strongbox outside Suite 302",
            _ => "behind the sealed garage wall",
        }
    }

    fn confront_suspect(&mut self, id: usize, ledger: &ClueLedger, mentions_pair: bool) -> String {
        if id == self.dream.answer {
            if !ledger.any_clue {
                self.assess(id, 1);
                return match self.dream.index {
                    0 => "Accusing me with nothing in your hands? I’m here for the wedding like everyone else—check the garage or the suites before pointing fingers.".into(),
                    1 => "You don’t have a shred of proof. If a print is missing, talk to Inez or check outside Suite 302 instead of grilling me.".into(),
                    _ => "Wild guesses don’t make a case. Julian was standing right by the microphone during sound check—go find real evidence first.".into(),
                };
            }
            self.assess(id, 2);
            let tell = culprit_tell(id);
            if ledger.has_direct_reveal {
                return match self.dream.index {
                    0 => format!(
                        "{tell} Keep your voice down—the dance is about to start and Mira begged for no scene before the last car pulls up."
                    ),
                    1 => format!(
                        "{tell} Lower your voice—if that receipt reaches Julian before the toast, the whole evening shatters. Some secrets were meant to spare Mira."
                    ),
                    _ => format!(
                        "{tell} Don’t say that aloud—the toast is starting. If that backup tape gets out, everyone hears what Julian’s family buried."
                    ),
                };
            }
            if ledger.has_breach_clue || ledger.has_partial {
                return match self.dream.index {
                    0 => format!(
                        "{tell} A stray initial behind the garage wall proves nothing—Omar mixes up luggage tags before the dance. Ask him, not me."
                    ),
                    1 => format!(
                        "{tell} A smudged signature or a scrap of paper proves nothing—Inez was rushing the print count before the toast. Check Suite 302 yourself."
                    ),
                    _ => format!(
                        "{tell} One letter on a stray wire means nothing—Julian was hovering right over the microphone during sound check. Ask him before the toast."
                    ),
                };
            }
            if ledger.has_pair || mentions_pair {
                let site = match self.dream.index {
                    0 => "the garage",
                    1 => "Suite 302",
                    _ => "the microphone",
                };
                return format!(
                    "{tell} Two names in a dream prove nothing—plenty of guests walked past {site} before the schedule started. Go deeper if you want a real case."
                );
            }
            let (event, staff) = match self.dream.index {
                0 => ("the dance", "Omar"),
                1 => ("the toast", "Inez"),
                _ => ("the toast", "Julian"),
            };
            return format!(
                "{tell} Whatever note you found doesn’t have my name on it. Things go missing before {event}—go bother {staff} instead of cornering me."
            );
        }

        let alibi = match id {
            2 => "It wasn’t me—I’ve been at the photo booth calibrating my camera all evening.",
            3 => "Not me—I’ve been at the piano running through the set list in plain sight.",
            4 => "Wrong guest—I’ve been right here with Mira’s guests since the doors opened.",
            _ => {
                "You’ve got the wrong man—I’ve been anchored at the bar keeping Julian’s glass full."
            }
        };
        let lead = self.dream_gated_lead();
        if ledger.suspect_in_pair(id) || mentions_pair {
            format!(
                "{alibi} If a dream paired my name with someone else’s, enter another guest’s dream (F) or check {lead}."
            )
        } else if ledger.any_clue {
            format!(
                "{alibi} Whatever your notes say, step into someone else’s dream (F) or breach {lead} with Tab."
            )
        } else {
            format!(
                "{alibi} If you want the real answer, enter someone else’s dream (F) or look {lead}."
            )
        }
    }

    fn cross_question_reply(&self, id: usize, other: usize) -> String {
        if id == 2 && other == 0 && self.dream.index == 0 && id != self.dream.answer {
            return "Mira slipped out of the suites with someone in the dark at dawn, heading for the garage. You’d have to look inside a dream (F) to know who.".into();
        }
        let sight = self
            .recent_sighting(id, other)
            .map(|place| format!("I saw {} near the {place}. ", NAMES[other]))
            .unwrap_or_default();
        let detail = match other {
            0 => match self.dream.index {
                0 => {
                    "Mira keeps glancing toward the suites and the garage. Catch her alone or enter her dream (F) if you want what she’s hiding."
                }
                1 => {
                    "Mira’s been shaken since the portrait vanished. She stays guarded in the crowd—talk privately or slip into her dream (F)."
                }
                _ => {
                    "Mira went tense the moment the microphone whistled. Get her somewhere quiet or step into her dream (F)."
                }
            },
            1 => match self.dream.index {
                0 => {
                    "Julian’s rehearsing his toast and ignoring the whispers. If he noticed anything near the suites, it’s buried in his dream (F)."
                }
                1 => {
                    "Julian hates family scenes and keeps his eyes on the ballroom. Check his dream (F) if you think he spotted someone by Suite 302."
                }
                _ => {
                    "Julian stood right beside the microphone when it whistled during sound check. Ask him about the mic, or check his dream (F)."
                }
            },
            2 => {
                "Ada’s been hovering around the photo booth and watching the suites through her lens. She seems guarded—worth entering her dream (F)."
            }
            3 => {
                "Nico barely leaves the piano, yet he overhears half the hall. He’s tight-lipped out here—enter his dream (F) to hear what stuck."
            }
            4 => {
                "Tess drifts between Mira’s guests and the suites, smiling past hard questions. She’s guarded enough to check her dream (F)."
            }
            5 => {
                "Leon keeps watch from the bar with one eye on the garage doors. He won’t crack out here—step into his dream (F)."
            }
            6 => match self.dream.index {
                1 => {
                    "Inez counted every print and logged the lockbox. Ask her about the inventory, or check the strongbox outside Suite 302."
                }
                _ => {
                    "Inez tracks every minute of this reception and misses nothing near the suites. Her real worries stay locked in her dream (F)."
                }
            },
            _ => match self.dream.index {
                0 => {
                    "Omar handles every car and bag going down to the garage. Ask him about the luggage, or check behind the sealed garage wall."
                }
                _ => {
                    "Omar sees whoever slips toward the garage, though he stays discreet on duty. Enter his dream (F) to see what he remembers."
                }
            },
        };
        format!("{sight}{detail}")
    }

    fn dream_safe_hint(&self, id: usize) -> String {
        match id {
            0 => "My stopped watch locks away everything I can’t say aloud. You’d have to enter my dream with F and crack the safe with Tab to read it.",
            1 => "Every doubt I have is sealed behind two wedding rings in my head. Press F near a guest to enter their dream and Tab to break their safe.",
            2 => "I keep my unfixed shots locked behind a darkroom lens in my mind. Only someone who dives into a dream with F and cracks the safe with Tab sees them.",
            3 => "The notes I won’t play stay tangled inside my piano strings, bolted shut. Enter a dream with F and reshape it with Tab to open that safe.",
            4 => "I lock my oldest memories behind glass with a butterfly—untouchable out here. You’d need to enter my dream with F and force the safe with Tab.",
            5 => "Every secret I keep sits locked on a chessboard inside my head. Nobody gets past that safe unless they drop into a dream with F and bend it with Tab.",
            6 => "I seal away what doesn’t fit the schedule inside an hourglass of my own. Press F near a guest to enter their dream, and Tab to crack their subconscious safe.",
            _ => "Out here I just hold the keys; the real memory stays locked behind a steering wheel in my mind. Slip into a dream with F and use Tab on the safe.",
        }
        .into()
    }

    fn memory_safe_reply(&self, id: usize, world: &World) -> String {
        let keepsake = keepsake_defense(world.owner);
        if self.has_sealed_safe() {
            if id == world.owner {
                format!(
                    "You don’t belong inside my mind. The subconscious safe guarding my {keepsake} stays sealed unless you bend this dream with Tab."
                )
            } else {
                format!(
                    "The whole room is turning to watch you. {}’s subconscious safe is still sealed—shape the dream with Tab if you dare crack it.",
                    world.room.host
                )
            }
        } else if id == world.owner {
            format!(
                "You broke my safe open… the {keepsake} is exposed. Take the memory and wake up before this place collapses around you."
            )
        } else {
            format!(
                "The safe is already breached—{}’s defenses are failing. Read the {keepsake} and get out before the dream kicks you back.",
                world.room.host
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::NAMES;

    fn face_guest(g: &mut Game, id: usize) {
        let offset = glam::vec2(0., 1.35);
        g.camera.p = g.people[id].pos + offset;
        g.camera.yaw = crate::data::bearing(offset);
    }

    #[test]
    fn confronting_culprit_with_clues_raises_distrust_and_never_confesses_early() {
        for seed in 1737324..1737327 {
            let mut g = Game::new(seed).unwrap();
            let culprit = g.dream.answer;
            let name = NAMES[culprit];

            // Without clues: minor distrust (+3), guarded denial, no leak.
            let before = g.people[culprit].anxiety;
            let no_clue_reply = g.local_reply(culprit, "Did you do it? Confess!");
            assert_eq!(g.people[culprit].anxiety, before + 3);
            assert!(!no_clue_reply.contains(name), "{no_clue_reply}");

            // With a Layer-1 {pair} dream clue: raises distrust via assess(id, 2) (+10),
            // drops a behavioral tell, deflects without confessing.
            let partner = 2 + ((culprit - 2) ^ 1);
            let pair = format!(
                "{} and {}",
                NAMES[culprit.min(partner)],
                NAMES[culprit.max(partner)]
            );
            g.notes
                .push(format!("Mira  /  Two names appeared together: {pair}."));
            let before_pair = g.people[culprit].anxiety;
            let pair_reply = g.local_reply(culprit, "My dream clue paired you—was it you?");
            assert_eq!(g.people[culprit].anxiety, before_pair + 10);
            assert!(pair_reply.contains("Two names in a dream"), "{pair_reply}");
            assert!(!pair_reply.contains(name), "{pair_reply}");

            // With a partial / breach clue: still +10 distrust, no direct confession.
            let who = NAMES[culprit];
            g.notes.push(format!(
                "Julian  /  A hidden slip ends in “{}”.",
                &who[who.len() - 2..]
            ));
            let before_partial = g.people[culprit].anxiety;
            let partial_reply = g.local_reply(culprit, "I found proof behind the garage wall.");
            assert_eq!(g.people[culprit].anxiety, before_partial + 10);
            assert!(!partial_reply.contains(name), "{partial_reply}");

            // With hard Layer-3 evidence: still raises distrust and reacts as cornered.
            g.notes
                .push(format!("Mira  /  The dial shows {name} red-handed."));
            let before_direct = g.people[culprit].anxiety;
            let direct_reply = g.local_reply(culprit, "I have the receipt—confess!");
            assert_eq!(g.people[culprit].anxiety, before_direct + 10);
            assert!(
                direct_reply.contains("voice") || direct_reply.contains("aloud"),
                "{direct_reply}"
            );
        }
    }

    #[test]
    fn confronting_innocent_suspects_gives_role_alibis_and_points_to_dream_leads() {
        let expected_alibis = [
            (2, "photo booth"),
            (3, "piano"),
            (4, "Mira’s guests"),
            (5, "bar"),
        ];
        for seed in 1737324..1737327 {
            let mut g = Game::new(seed).unwrap();
            let culprit = g.dream.answer;
            let culprit_name = NAMES[culprit];

            for (id, alibi_keyword) in expected_alibis {
                if id == culprit {
                    continue;
                }
                let before = g.people[id].anxiety;
                let reply = g.local_reply(id, "I have evidence—was it you? Confess!");
                assert_eq!(g.people[id].anxiety, before);
                assert!(
                    reply.contains(alibi_keyword),
                    "expected {alibi_keyword} in {reply}"
                );
                assert!(reply.contains("(F)"), "should point to dream dive: {reply}");
                assert!(
                    reply.contains("garage") || reply.contains("strongbox"),
                    "should point to dream-gated lead: {reply}"
                );
                assert!(
                    !reply.contains(culprit_name),
                    "innocent suspect leaked {culprit_name}: {reply}"
                );
            }

            // Mentioning a {pair} clue to an innocent paired suspect gives pair-aware alibi.
            let innocent = 2 + ((culprit - 2) ^ 1);
            let pair = format!(
                "{} and {}",
                NAMES[culprit.min(innocent)],
                NAMES[culprit.max(innocent)]
            );
            g.notes.push(format!("Mira  /  Tags show {pair}."));
            let reply = g.local_reply(innocent, &format!("My dream says {pair}."));
            assert!(reply.contains("paired my name"), "{reply}");
            assert!(!reply.contains(culprit_name), "{reply}");
        }
    }

    #[test]
    fn cross_questioning_gives_role_grounded_impressions_without_surface_leaks() {
        for seed in 1737324..1737327 {
            let mut g = Game::new(seed).unwrap();
            let culprit = g.dream.answer;
            let culprit_name = NAMES[culprit];
            let innocent = (2..=5).find(|&i| i != culprit).unwrap();
            let speaker = (2..=5).find(|&i| i != culprit && i != innocent).unwrap();

            for prompt in [
                format!("What about {}?", NAMES[innocent]),
                format!("Did you see {}?", NAMES[innocent]),
                format!("Do you suspect {}?", NAMES[innocent]),
                format!("Can I trust {}?", NAMES[innocent]),
                format!("Does {} have an alibi?", NAMES[innocent]),
                format!("{}, what about {}?", NAMES[speaker], NAMES[innocent]),
            ] {
                let reply = g.local_reply(speaker, &prompt);
                assert!(
                    reply.contains("(F)"),
                    "cross-question should hint at dream dive for {prompt}: {reply}"
                );
                assert!(
                    !reply.contains(culprit_name),
                    "cross-question about innocent leaked {culprit_name} on '{prompt}': {reply}"
                );
            }

            // Sighting a guest weaves live spatial observation into the impression.
            g.people[innocent].pos = g.people[speaker].pos + glam::vec2(0.5, 0.);
            let sighted_reply = g.local_reply(speaker, &format!("What about {}?", NAMES[innocent]));
            assert!(
                sighted_reply.contains("I saw "),
                "expected live sighting in {sighted_reply}"
            );

            // Asking about the culprit on the surface must not expose guilt differently.
            let about_culprit = g.local_reply(speaker, &format!("Do you suspect {culprit_name}?"));
            assert!(about_culprit.contains("(F)"), "{about_culprit}");
            assert!(
                !about_culprit.contains("guilty") && !about_culprit.contains("confess"),
                "{about_culprit}"
            );
        }
    }

    #[test]
    fn dream_and_safe_queries_hint_personal_defenses_in_hotel() {
        let defenses = [
            (0, "watch"),
            (1, "rings"),
            (2, "darkroom lens"),
            (3, "piano strings"),
            (4, "butterfly"),
            (5, "chessboard"),
            (6, "hourglass"),
            (7, "steering wheel"),
        ];
        let mut g = Game::new(1737324).unwrap();
        let culprit_name = NAMES[g.dream.answer];

        for (id, defense) in defenses {
            for prompt in [
                "Tell me about your dream.",
                "What is locked in your subconscious safe?",
                "What is your keepsake?",
            ] {
                let reply = g.local_reply(id, prompt);
                assert!(
                    reply.contains(defense),
                    "guest {} ({}) missing defense '{defense}' on '{prompt}': {reply}",
                    id,
                    NAMES[id]
                );
                assert!(
                    reply.contains("F") && reply.contains("Tab"),
                    "guest {} missing F/Tab hint: {reply}",
                    NAMES[id]
                );
                assert!(
                    !reply.contains(culprit_name),
                    "dream hint leaked {culprit_name}: {reply}"
                );
            }
        }
    }

    #[test]
    fn personal_dream_projections_react_to_sealed_and_breached_safe() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        face_guest(&mut g, 2);
        g.enter_memory().unwrap();
        assert!(g.set.memory.is_some());
        assert!(g.has_sealed_safe());

        // Host (Ada, 2) and a projection visitor (Nico, 3) react while safe is sealed.
        let host_sealed = g.local_reply(2, "What is inside the safe?");
        assert!(
            host_sealed.contains("darkroom lens")
                && host_sealed.contains("sealed")
                && host_sealed.contains("Tab"),
            "{host_sealed}"
        );
        let visitor_sealed = g.local_reply(3, "Tell me about this dream safe.");
        assert!(
            visitor_sealed.contains("sealed") && visitor_sealed.contains("Tab"),
            "{visitor_sealed}"
        );

        // Once the safe is breached, projections react to the exposed keepsake.
        g.safe_opened = true;
        assert!(!g.has_sealed_safe());
        let host_open = g.local_reply(2, "I opened the safe.");
        assert!(
            host_open.contains("exposed") && host_open.contains("darkroom lens"),
            "{host_open}"
        );
        let visitor_open = g.local_reply(3, "What happened to the vault?");
        assert!(
            visitor_open.contains("breached") && visitor_open.contains("darkroom lens"),
            "{visitor_open}"
        );
    }

    #[test]
    fn zero_early_culprit_leaks_across_all_three_missions_and_prompts() {
        let prompts = [
            "Who did it?",
            "Confess!",
            "Are you lying?",
            "Was it you?",
            "I have evidence against you.",
            "Tell me about the garage.",
            "What is in the strongbox?",
            "Tell me about the receipt.",
            "Tell me about the backup tape.",
            "What is your secret?",
            "Tell me about your dream.",
            "What is locked in your safe?",
            "What about Mira?",
            "Do you suspect Julian?",
            "Did you see Omar?",
            "Can I trust Inez?",
        ];
        for seed in 1737324..1737327 {
            for (id, guest_name) in NAMES.iter().enumerate() {
                for prompt in prompts {
                    let mut g = Game::new(seed).unwrap();
                    let culprit_name = NAMES[g.dream.answer];
                    let reply = g.local_reply(id, prompt);
                    assert!(
                        !reply.contains(culprit_name),
                        "seed {seed} mission {} guest {guest_name} leaked {culprit_name} on '{prompt}': {reply}",
                        g.dream.index,
                    );
                }
            }
        }
    }

    #[test]
    fn existing_salutations_negations_escorts_and_whereabouts_stay_intact() {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        assert_eq!(g.local_reply(2, "Hi"), "Hi. Don’t mind the camera.");
        assert_eq!(
            g.local_reply(2, "Don't check the garage"),
            "All right. I won’t."
        );
        let follow = g.local_reply(0, "Could we talk in private?");
        assert!(follow.contains("follow"), "{follow}");
        assert_eq!(g.people[0].follow, Some(crate::game::Follow::Player));

        g.people[1].pos = glam::vec2(0., 13.);
        let where_julian = g.local_reply(0, "Where is Julian?");
        assert!(where_julian.contains("Julian"), "{where_julian}");
    }
}
