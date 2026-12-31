//! Playable examples of ordinary Architect requests. The preview has no
//! authority over the simulation. Playing a card invokes the authored rule.
//! Inserting its words into the composer gives the live model creative control.
use crate::{data::heading, game::Game};
use dream_layers::Depth;

#[derive(Clone, Copy)]
enum Place {
    Anywhere,
    Ballroom,
    Indoor,
    Archive,
}
#[derive(Clone, Copy)]
enum Recipe {
    // Existing local vocabulary. Keep prompts and typed shortcuts in sync.
    Spoken,
    Script(&'static str),
    InFront(&'static str),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Passage,
    Sight,
    Perspective,
    Time,
    Discovery,
    Clue,
    Landscape,
}

pub struct Study {
    pub purpose: Purpose,
    pub title: &'static str,
    pub request: &'static str,
    pub hint: &'static str,
    pub picture: &'static [u8],
    place: Place,
    recipe: Recipe,
}

use Place::*;
use Purpose::*;
use Recipe::*;
static BOOK: &[Study] = &[
    Study {
        purpose: Passage,
        title: "The other ballroom",
        request: "Build a mirrored ballroom",
        hint: "Look above the wedding. Press E at the foot of the red stair to walk onto the ceiling.",
        picture: include_bytes!("studies/upstairs.jpg"),
        place: Ballroom,
        recipe: Spoken,
    },
    Study {
        purpose: Sight,
        title: "The falling river",
        request: "Build a water loop",
        hint: "Follow the ruby uphill. Press Q beside the wheel to reverse the current.",
        picture: include_bytes!("studies/water.jpg"),
        place: Anywhere,
        recipe: Spoken,
    },
    Study {
        purpose: Sight,
        title: "The water remembers",
        request: "Make the water remember her",
        hint: "Give her five seconds to gather and the bride will come to look. Then say: let it fall.",
        picture: include_bytes!("studies/double.jpg"),
        place: Ballroom,
        recipe: Spoken,
    },
    Study {
        purpose: Sight,
        title: "Every glass at once",
        request: "Lift the water",
        hint: "Walk under it and look up at the lamps. Then say: let it fall.",
        picture: include_bytes!("studies/afloat.jpg"),
        place: Ballroom,
        recipe: Spoken,
    },
    Study {
        purpose: Sight,
        title: "Water music",
        request: "Float a glass jellyfish above the aisle",
        hint: "Watch the bell breathe. Walk underneath to see the loose strands catch the light.",
        picture: include_bytes!("studies/medusa.jpg"),
        place: Indoor,
        recipe: Script(include_str!("studies/medusa.js")),
    },
    Study {
        purpose: Passage,
        title: "Three gravities",
        request: "Build three galleries",
        hint: "Walk up the carpet. Look across the room for guests standing on the wall.",
        picture: include_bytes!("studies/galleries.jpg"),
        place: Anywhere,
        recipe: Spoken,
    },
    Study {
        purpose: Sight,
        title: "The clockwork nautilus",
        request: "Send a clockwork nautilus down the aisle",
        hint: "Look up for the shell. Two meshing wheels turn as the fins open and close.",
        picture: include_bytes!("studies/nautilus.jpg"),
        place: Indoor,
        recipe: Script(include_str!("studies/nautilus.js")),
    },
    Study {
        purpose: Passage,
        title: "The watchmaker’s ribbon",
        request: "Build a Möbius strip",
        hint: "Follow the rail until the clock comes back upside down. A second circuit turns it upright.",
        picture: include_bytes!("studies/ribbon.jpg"),
        place: Anywhere,
        recipe: Spoken,
    },
    Study {
        purpose: Perspective,
        title: "The moving aperture",
        request: "Build a jeweled impossible triangle",
        hint: "Face open space. Three moving pieces meet from one viewpoint. Step sideways to split them.",
        picture: include_bytes!("studies/aperture.jpg"),
        place: Indoor,
        recipe: InFront(include_str!("studies/aperture.js")),
    },
    Study {
        purpose: Perspective,
        title: "The fourth lantern",
        request: "Turn a tesseract in front of me",
        hint: "Watch the smaller cube turn itself inside out. Walk around it to see the projection in depth.",
        picture: include_bytes!("studies/dimension.jpg"),
        place: Indoor,
        recipe: InFront("animate('Fourth lantern',tesseract(),mark,{yaw,face:false,ground:false})"),
    },
    Study {
        purpose: Landscape,
        title: "Above the treeline",
        request: "Take me to the mountains",
        hint: "Follow the river. Try raising the mountains or flattening the hills. Press E to return.",
        picture: include_bytes!("studies/highlands.jpg"),
        place: Anywhere,
        recipe: Script(include_str!("studies/highlands.js")),
    },
    Study {
        purpose: Landscape,
        title: "The rising river",
        request: "Fold the city over the river and take me there",
        hint: "Walk toward the bend. The ground carries you up with it. Press E to return.",
        picture: include_bytes!("studies/avenue.jpg"),
        place: Anywhere,
        recipe: Script("fold({azimuth:90,radius:17,seconds:6});roam('hinge')"),
    },
    Study {
        purpose: Passage,
        title: "An endless reception",
        request: "Open a portal",
        hint: "Walk down the centre of the red carpet. Look back through the doorway you just crossed.",
        picture: include_bytes!("studies/doors.jpg"),
        place: Ballroom,
        recipe: Spoken,
    },
    Study {
        purpose: Time,
        title: "The fifth lift",
        request: "Build the fifth lift with two clocks",
        hint: "Circle the lift for slow or fast time. In 211 or 511, press Q to call the car, then Q inside to descend.",
        picture: include_bytes!("studies/lift.jpg"),
        place: Anywhere,
        recipe: Script(
            "fifthLift();onRoom(211,'timeScale(.5)','Slow time by half');onRoom(511,'timeScale(2)','Double the speed of time')",
        ),
    },
    Study {
        purpose: Sight,
        title: "The midnight sleeper",
        request: "Run a sleeper through the streets",
        hint: "Step up to the rails. The train runs in both directions. E brings you back inside.",
        picture: include_bytes!("studies/underpass.jpg"),
        place: Anywhere,
        recipe: Script("animate('Midnight','train','street',{speed:6})"),
    },
    Study {
        purpose: Passage,
        title: "One flight forever",
        request: "Build an endless staircase",
        hint: "Go up four flights. Keep an eye on the clock as you come back to your first landing.",
        picture: include_bytes!("studies/stairs.jpg"),
        place: Anywhere,
        recipe: Spoken,
    },
    Study {
        purpose: Clue,
        title: "Afterlight",
        request: "Scatter a sapphire into twelve pieces",
        hint: "Find the double ring on the right of the carpet. Follow the arrow and hold the jewel in sight.",
        picture: include_bytes!("studies/afterlight.jpg"),
        place: Ballroom,
        recipe: Script(include_str!("studies/afterlight.js")),
    },
    Study {
        purpose: Time,
        title: "The second eclipse",
        request: "Slow time when the moons align",
        hint: "Stand in the gold ring just off the right side of the carpet. Look up and left until the moons meet.",
        picture: include_bytes!("studies/eclipse.jpg"),
        place: Ballroom,
        recipe: Script(include_str!("studies/eclipse.js")),
    },
    Study {
        purpose: Discovery,
        title: "A clock in the darkroom",
        request: "Light the negative with a lap of the clock",
        hint: "Q at the wheel picks the stairs. Wait for the fold, then complete a lap to light the archive.",
        picture: include_bytes!("studies/negative.jpg"),
        place: Archive,
        recipe: Script(include_str!("studies/negative.js")),
    },
];

impl Study {
    pub fn clue(&self, g: &Game) -> Option<&'static str> {
        if self.purpose == Clue && g.frame.is_none() && g.set.depth == Depth::Hotel {
            g.dream.mission().alignment_clue.as_deref()
        } else {
            None
        }
    }

    pub fn label(&self, g: &Game) -> &'static str {
        match self.purpose {
            Passage => "PASSAGE",
            Sight => "SPECTACLE",
            Perspective => "ILLUSION",
            Time => "TIME",
            Discovery => "DARKROOM",
            Clue if self.clue(g).is_some() => "FIND A CLUE",
            Clue => "ALIGNMENT",
            Landscape => "LANDSCAPE",
        }
    }

    fn allowed(&self, g: &Game) -> bool {
        match self.place {
            Anywhere => true,
            Indoor => g.excursion.is_none(),
            Ballroom => g.set.depth == Depth::Hotel && g.excursion.is_none(),
            Archive => g.set.depth == Depth::Archive,
        }
    }
}

pub fn available(g: &Game) -> impl Iterator<Item = &'static Study> {
    BOOK.iter().filter(|s| s.allowed(g))
}

/// Keep cue ownership on the host. A caption, prop name or user-defined
/// alignment by itself can never grant the mission reward.
pub fn authored(code: &str) -> Option<&'static Study> {
    BOOK.iter()
        .find(|s| matches!(s.recipe, Script(script) if script == code))
}

pub fn recipe(g: &Game, words: &str) -> Option<(String, usize)> {
    let card = available(g).find(|s| s.request.eq_ignore_ascii_case(words))?;
    let code = match card.recipe {
        Spoken => return None,
        Script(script) => script.into(),
        InFront(script) => {
            let camera = g.camera;
            let mark = camera.p - heading(camera.yaw) * 4.;
            let yaw = camera.yaw.to_degrees().rem_euclid(360.);
            format!(
                "const mark=[{},{},{}],yaw={yaw};\n{script}",
                mark.x,
                camera.eye - 1.63,
                mark.y
            )
        }
    };
    Some((code, 2))
}
