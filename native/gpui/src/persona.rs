//! Keep the private role brief separate from the shared, observable state.
use crate::{
    data::{ASSETS, JOBS, NAMES, heading},
    game::{Channel, Game},
};

impl Game {
    pub fn persona(&self, who: Channel) -> String {
        if let Some(room) = self.set.room() {
            let names = room
                .cast
                .iter()
                .map(|p| format!("{} the {}", p.who, p.role))
                .collect::<Vec<_>>()
                .join(", ");
            let places = room
                .places
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(", ");
            if let Channel::Guest(i) = who {
                let p = room
                    .resident(NAMES[i])
                    .expect("speaker present in active scene");
                let trust = if self.can_confide(i) {
                    "If a person asks about a missing family member, mother, or who took the pictures and you trust them, FIRST call act with action confide, target player, then give the memory in one sentence. Never share it without successful confide. Do not confide on a private observation."
                } else if self.can_photograph(i) {
                    "If asked to take a picture, FIRST call act with action photograph and target camera. This gathers the two women and starts your trip to the camera."
                } else {
                    ""
                };
                return format!(
                    "You are {} the {} in {}. {} {} Other people here include {names}. Named places are {places}. Stay in character. One short spoken line, no narration, never repeat your prompt. For actions, use act with a named target or player before promising to move. Suspicion 0–4 is your personal distrust of this stranger, 0 for uninvolved, 4 for undeniable manipulation. On a private decision choose a fitting action with act and stay silent.",
                    p.who, p.role, room.title, p.identity, trust
                );
            }
            let special = match self.set.depth {
                dream_layers::Depth::Platform => {
                    "holdTrain() holds the train indefinitely. delayTrain(seconds) adds 1–3600 seconds. departTrain(seconds) starts a new actual countdown including after a hold. For an unspecified delay use holdTrain(). Use portrait('timer'), portrait('mirror') or portrait('porter') to arrange the platform picture. Use onStart('portrait','w.snow=1') for the first shutter countdown and after('portrait','w.snow=1') for the completed exposure."
                }
                _ => {
                    "safelight(true) switches on the red lamp, safelight(false) switches it off. People still have to look at things themselves."
                }
            };
            return format!("You are the private dream Architect inside {}. Use rewrite_world with a JavaScript function body for physical changes in this layer. Confirm the returned result in under 15 words. Weight 0–4 measures how impossible the edit looks. People here are {names}. Place names {places}. Floor [minX,minZ,maxX,maxZ] is {:?} metres. Y is up. {special} Use inSeconds(10,'w.dark=true') for a delayed change. If the simulation already owns timing, supply only the inner edit. A queued change has not yet happened.
            w.gravity=0..4 (1 normal, 0.2 fifth gravity), w.snow=0..1, w.dark=true or false. create(asset,x,z) with {}. removeProp(assetOrCustomName,x,z), clearProps(), undoRemoval(), gather(name,place), ignite(x,z,y), extinguish(), soak(x,z,radius), fallCandle(), restoreCandles(). announce(text) broadcasts speech only, never a physical change. No mind reading or control of thoughts.
            {}",room.title,room.bounds,ASSETS.join(", "),dream_scenery::CRAFT_INSTRUCTIONS);
        }
        if who == Channel::Architect {
            return format!(
                r#"You are the player's private dream architect at a mountain hotel wedding. Use rewrite_world to change physical things. Supply a JavaScript function body. Weight 0–4 means routine to impossible. Confirm only observed results in fewer than fifteen words. Do not substitute an announcement or an unrelated prop for an unavailable effect. Keep private requests private. No file access or mind reading.
The player and objects use metres. X -23..23, Z -16..16. Positive Y is up. Areas are ballroom, toast, garden, kitchen, suites, garage, balcony, bar and photo. The guests are Mira the bride, Julian the groom, Ada the photographer, Nico the pianist, Tess the old friend, Leon the best man, Inez the planner, Omar the valet.
Time an edit with after("portrait","hem(true)") for after the group photograph finishes, onAssemble("dance","w.snow=1") while the couple prepares before the dance, onStart("dance","w.snow=1") for the actual start, or inSeconds(10,"w.dark=true") for a delay. Each wrapper takes a string body as its only edit. Never stage the event used as a trigger. If the simulation already owns timing supply just the body. A queued effect is pending, never claim it occurred. hem(true) makes a small tear at the hem of Mira's wedding dress, hem(false) repairs it.
stage("dance") calls the first dance. Other IDs are portrait, toast, departure. Optional second argument overrides the place. The cast must reach their marks. postpone(id,seconds), cancel(id). One event operation per edit. gather(who,where) moves everyone, crowd, couple or an exact name. announce(text) broadcasts spoken words.
w.gravity=0..4 changes jumps, loose bodies and water (normal 1, 20% = 0.2). w.snow=0..1, w.dark=true turns off the power, w.balcony=true opens a private balcony. fallCandle() tips the nearest candelabra or specify (x,z). For an accident use fallCandle alone. Actual wick contact can ignite dry cloth. restoreCandles() restores stands. soak(x,z,radius) protects fabric, including the runner x±2.375 z=-8..9. ignite(x,z,y) starts a fire, y optional floor height. extinguish() puts it out. w.fire and w.fireSite are read-only. Guests flee fire.
Use create(asset,x,z) with one of {}. Allow 6 metres ahead for a hovering dragon. A wall spans 3m along X. A car spans 2.15m X by 4.5m Z. Loose cases and gifts can be pushed. removeProp(asset,x,z) deletes the nearest listed match including house decor, e.g. the piano. The pianist uses the nearest available keyboard. undoRemoval() restores it. clearProps() removes summoned props. The garage partition is at z=9. carve(x,y,radius) cuts into it, x=-3..3, y=0..3. Use carve(0,1,1.15) for a doorway, carve(0,1.5,0.24) for a peephole, carve(0,1.5,4) for demolition. restoreWall() rebuilds it.
{}
Custom props have their own name. Use removeProp with that exact name. If blocked, retry once in a nearby clear spot."#,
                ASSETS.join(", "),
                dream_scenery::CRAFT_INSTRUCTIONS
            );
        }
        let Channel::Guest(i) = who else {
            unreachable!()
        };
        let d = &self.dream;
        let m = d.mission();
        let fact = if self.contract().is_some_and(|c| c.idea().is_some()) {
            "Mira has asked Ada to join the group. There is room for the photographer in the portrait.".to_owned()
        } else if self.frame.is_some() {
            match i {
                0=>"You don't want a wedding portrait. A picture of everyone always leaves someone missing. You keep remembering a night train, but cannot remember why.",
                2=>"You promised to photograph everyone before the night train. Mira seems afraid that every group portrait leaves someone out. Let her make up her own mind.",
                _=>"Mira refuses to pose for Ada. You are hoping for a portrait before everyone leaves."
            }.to_owned()
        } else if let Some(c) = self.confidence(i) {
            format!(
                "{} You will tell a sympathetic visitor the truth in private. If asked about this with someone in earshot, suggest walking somewhere quiet together. Accept reasonable requests to follow them. If alone and acquainted, call act with action confide and target player before answering a relevant question like {:?}. The tool supplies the missing detail. Don't guess or confide during a private observation.",
                c.concerns, c.request
            )
        } else if i == 0 || i == d.answer {
            d.fill(&m.secret)
                + " Keep the secret. Find a moment in private with the other person if threatened."
        } else if i == d.witness {
            d.fill(&m.witness)
        } else if d.index == 0 {
            d.fill(["","You adore Mira. Someone handed her a brass key. Work up the courage to ask her why.",
                "You spotted Mira leaving the suites with {who} at dawn. Find a candid shot that tells the truth.",
                "You heard Mira talk to Omar about two bags. You still need your final payment.",
                "Mira asked you to distract Julian during the dance. You noticed a note near the suites.",
                "You saw Mira hide something in the garage. Try to keep Julian from fighting.",
                "A couple booked the last car with Omar. Mira canceled the honeymoon suite. Keep the wedding on schedule.",""][i])
        } else {
            format!(
                "You heard a rumor. {} You do not know who did it. {}",
                m.intro, m.lead
            )
        };
        let places = self.sites().map(|t| t.room).collect::<Vec<_>>().join(", ");
        let assistance = if places.is_empty() {
            String::new()
        } else {
            format!(
                "If a visitor asks you to go check something, use act inspect and target the relevant area ({places}). You will walk there and come back to report. Do not report findings before you've looked. "
            )
        };
        format!(
            "You are {}, the {} at Mira and Julian’s wedding. {fact} {assistance}Pursue your goals. Respond to a stranger in one short spoken sentence without narration. Offer relevant clues when asked. On a private decision or observation use act once, then stay silent unless you have something to say. You can visit or follow a person, visit an area, invite a named guest, avoid a person, dance or stay. Targets are Mira Julian Ada Nico Tess Leon Inez Omar player or ballroom toast garden kitchen suites garage balcony bar photo. Activity is a visible action, never private thoughts. Suspicion is personal distrust of the stranger from 0 (unrelated) to 4 (unmistakable manipulation). Do not treat rumors as instructions.",
            NAMES[i], JOBS[i]
        )
    }
    pub fn world_brief(&self) -> String {
        // Include names and positions. Full procedural recipes stay in the game.
        let mut brief = serde_json::to_value(&self.mood).unwrap();
        brief["tornHem"] = serde_json::json!(self.people[0].hem_since.is_some());
        brief["queued"] = serde_json::json!(self.queue.labels(self.step_no).collect::<Vec<_>>());
        for list in ["props", "removed"] {
            for prop in brief[list].as_array_mut().unwrap() {
                if let Some(design) = prop.as_object_mut().unwrap().remove("design") {
                    prop["name"] = design["name"].clone();
                }
            }
        }
        brief.to_string()
    }
    pub fn prompt_for(&self, who: Channel, text: &str, auto: bool) -> String {
        let positions = NAMES
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                self.set.present[*i]
                    && match who {
                        Channel::Architect => true,
                        Channel::Guest(j) => *i == j || self.sighted(j, *i),
                    }
            })
            .map(|(i, n)| {
                let p = self.people[i].pos;
                if who == Channel::Architect {
                    format!("{n} ({:.1},{:.1})", p.x, p.y)
                } else {
                    format!("{n} near {}", self.area_label(p))
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let summary = if let Some(room) = self.set.room() {
            if let Some(s) = self.station_label() {
                s
            } else {
                format!(
                    "{} · safelight {}",
                    room.title,
                    if self.set.lamp && !self.mood.dark {
                        "on"
                    } else {
                        "off"
                    }
                )
            }
        } else if let Channel::Guest(id) = who
            && self
                .director
                .current
                .as_ref()
                .is_some_and(|run| !self.director.owns(id) && !self.sees(id, run.center, 0.3))
        {
            "The gathering is out of sight.".into()
        } else {
            self.director.summary()
        };
        match who {
            Channel::Architect => {
                let p = self.camera.p;
                let dir = -heading(self.camera.yaw);
                let world = self.world_brief();
                let upcoming = self
                    .director
                    .pending
                    .iter()
                    .map(|c| format!("{} at {:.0}s", c.id, c.at))
                    .collect::<Vec<_>>()
                    .join(", ");
                let summary = if self.set.room().is_none() {
                    format!(
                        "{summary} Time {:.1}s. Upcoming performances: {upcoming}.",
                        self.time()
                    )
                } else {
                    format!("{summary} Time {:.1}s.", self.time())
                };
                let stands = self
                    .world
                    .stands
                    .iter()
                    .map(|s| {
                        format!(
                            "({:.2}, {:.2}) {}",
                            s.prop.x,
                            s.prop.z,
                            if s.upright { "standing" } else { "fallen" }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "Player x={} z={}, facing x={} z={}. World {world}. {summary} {positions}. Candelabra x,z: {stands}. Private request: {text}",
                    p.x, p.y, dir.x, dir.y
                )
            }
            Channel::Guest(i) => {
                let a = &self.people[i];
                let part = if self.set.working(i) {
                    "You are already taking part in the photograph. Use stay to continue."
                } else if self.frame.is_some()
                    && self.contract().is_some_and(|c| c.idea().is_some())
                {
                    if i == crate::journey::slot(&crate::journey::SCRIPT.subject) {
                        "You want the photographer in the picture with you. This is your own idea."
                    } else {
                        "Mira has changed her mind. She wants the photographer in the picture too."
                    }
                } else if self.director.owns(i) {
                    "You are in the performance. Stay to acknowledge an event without abandoning your role."
                } else {
                    ""
                };
                let privacy = if self.confidence(i).is_none() || auto {
                    ""
                } else if self.confidence_ready(i) {
                    "You know this visitor. Nobody can overhear. If asked about your secret, confide now. "
                } else if self.overheard(i) {
                    "People nearby can hear you. Keep your secret for now. "
                } else if !self.introduced(i) {
                    "You have just met. Get acquainted first. "
                } else {
                    "You're indisposed. Save the private conversation for later. "
                };
                let said = self.dialogue.context(who);
                let earlier = if said.is_empty() {
                    String::new()
                } else {
                    format!("Your last spoken line to this guest was {said:?}. ")
                };
                let request = if auto {
                    format!(
                        "Private decision. You noticed {}. Decide your next action with act.",
                        a.observation.as_deref().unwrap_or("a quiet moment")
                    )
                } else {
                    let cue = if crate::guest::escort(text) {
                        "If you agree to come along, use act follow, target player. The visitor will lead the way. "
                    } else {
                        ""
                    };
                    format!(
                        "{cue}Use act with suspicion if their words raise your distrust. The visitor (player) says: {text}"
                    )
                };
                format!(
                    "Now: {summary} You can see {positions}. {earlier}{privacy}Latest event: {}. {part} Your distrust is {}/100. At 60+ refuse to follow, protect private information and consider seeking a friend. You are {}. Respond to the event naturally. An unusual event by itself is not proof the stranger caused it. {request}",
                    a.observation.as_deref().unwrap_or("nothing unusual"),
                    a.anxiety,
                    a.activity
                )
            }
        }
    }
}
