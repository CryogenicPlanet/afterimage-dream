//! The authored schedule, role bindings and both original seed streams.
use crate::native;
use anyhow::{Context, Result, ensure};
use glam::{Vec2, vec2};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
};

pub(crate) const FIXTURE_LIMIT: usize = 144;
pub const NAMES: [&str; 8] = [
    "Mira", "Julian", "Ada", "Nico", "Tess", "Leon", "Inez", "Omar",
];
pub const JOBS: [&str; 8] = [
    "Bride",
    "Groom",
    "Photographer",
    "Pianist",
    "Old friend",
    "Best man",
    "Planner",
    "Valet",
];
pub const PLACES: [(&str, Vec2); 9] = [
    ("ballroom", vec2(0., 0.)),
    ("toast", vec2(0., -5.)),
    ("garden", vec2(0., -13.)),
    ("kitchen", vec2(-17., 0.)),
    ("suites", vec2(17., 0.)),
    ("garage", vec2(0., 13.)),
    ("balcony", vec2(8., -12.)),
    ("bar", vec2(-7., 0.)),
    ("photo", vec2(7., 0.)),
];
pub const ASSETS: &[&str] = &[
    "lantern",
    "flowers",
    "table",
    "pillar",
    "dragon",
    "fountain",
    "candelabra",
    "gift",
    "tree",
    "obelisk",
    "throne",
    "arch",
    "car",
    "case",
    "wall",
    "chair",
    "rug",
    "door",
    "waterfall",
    "camera",
    "bench",
    "mirror",
    "clock",
    "cabinet",
    "bell",
    "enlarger",
    "safelight",
    "piano",
    "rangefinder",
    "microphone",
    "prints",
];
pub fn place(name: &str) -> Option<Vec2> {
    PLACES
        .iter()
        .find(|(s, _)| s.eq_ignore_ascii_case(name))
        .map(|(_, p)| *p)
}
pub fn area(p: Vec2) -> &'static str {
    PLACES
        .iter()
        .min_by(|a, b| p.distance_squared(a.1).total_cmp(&p.distance_squared(b.1)))
        .unwrap()
        .0
}
pub fn role(job: &str) -> usize {
    JOBS.iter()
        .position(|j| j.eq_ignore_ascii_case(job))
        .expect("unbound role")
}
pub fn xz(p: Vec2, y: f32) -> glam::Vec3 {
    glam::vec3(p.x, y, p.y)
}
pub fn heading(yaw: f32) -> Vec2 {
    vec2(yaw.sin(), yaw.cos())
}
pub fn bearing(v: Vec2) -> f32 {
    v.x.atan2(v.y)
}

#[derive(Clone)]
pub struct Resources {
    pub wardrobe: PathBuf,
    pub materials: PathBuf,
    pub bridge: PathBuf,
}
impl Resources {
    pub fn locate() -> Result<Self> {
        let bundled = std::env::current_exe()?
            .parent()
            .context("no executable directory")?
            .join("../Resources");
        let base = std::env::var_os("DREAM_RESOURCES")
            .map(PathBuf::from)
            .unwrap_or(bundled);
        let dirs = if base.join("Wardrobe/index.json").is_file() {
            Self {
                wardrobe: base.join("Wardrobe"),
                materials: base.join("materials"),
                bridge: base.join("bridge.py"),
            }
        } else {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
            Self {
                wardrobe: root.join("wedding/anatomy/Wardrobe"),
                materials: root.join("wedding/materials"),
                bridge: root.join("bridge.py"),
            }
        };
        for path in [&dirs.wardrobe, &dirs.materials, &dirs.bridge] {
            ensure!(path.exists(), "Missing {}", path.display());
        }
        Ok(dirs)
    }
}
pub fn read_json<T: serde::de::DeserializeOwned>(p: impl AsRef<Path>) -> Result<T> {
    let p = p.as_ref();
    Ok(serde_json::from_slice(
        &fs::read(p).with_context(|| format!("reading {}", p.display()))?,
    )?)
}

#[derive(Debug, Deserialize, Default, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Stationery {
    #[default]
    Letter,
    Place,
    Receipt,
    Program,
    Print,
}
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Cover {
    #[default]
    Bouquet,
    Camera,
    Microphone,
    Pair,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mission {
    pub title: String,
    #[serde(default)]
    pub cover: Cover,
    pub question: String,
    pub intro: String,
    pub lead: String,
    pub secret: String,
    pub witness: String,
    pub witness_index: usize,
    pub clues: BTreeMap<String, String>,
    /// One indirect piece of evidence which can also be found in Afterlight.
    pub alignment_clue: Option<String>,
    #[serde(default)]
    pub garden_item: Stationery,
    #[serde(default)]
    pub suite_item: Stationery,
    pub program: String,
    pub opportunity: Option<Opportunity>,
    pub confidence: Option<Confidence>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Confidence {
    pub role: String,
    pub concerns: String,
    pub request: String,
    pub topics: Vec<String>,
    pub line: String,
}
#[derive(Debug, Deserialize)]
pub struct Opportunity {
    pub during: String,
    pub from: Option<String>,
    pub place: String,
    pub after: f32,
    pub action: Gesture,
    pub seen: String,
}
#[derive(Debug, Deserialize)]
pub struct Programme {
    pub seconds: i32,
    pub cues: Vec<Cue>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Cue {
    pub at: f32,
    pub id: String,
    pub place: Option<String>,
}
impl Cue {
    pub fn event(&self) -> &'static Occasion {
        &BOOK.events[&self.id]
    }
    pub fn location(&self) -> &str {
        self.place.as_deref().unwrap_or(&self.event().place)
    }
    pub fn call_at(&self) -> f32 {
        self.at - self.event().lead
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Gesture {
    #[default]
    Idle,
    Watch,
    Pose,
    Toast,
    Cheers,
    Camera,
    Duet,
    Applause,
    Tickets,
    Key,
    Print,
    Recorder,
    Piano,
}
impl Gesture {
    pub fn activity(self) -> &'static str {
        match self {
            Self::Idle => "Mingling",
            Self::Watch => "Watching the gathering",
            Self::Pose => "Posing for the photograph",
            Self::Toast => "Giving a toast",
            Self::Cheers => "Raising a glass",
            Self::Camera => "Taking the photograph",
            Self::Duet => "Dancing with a partner",
            Self::Applause => "Applauding",
            Self::Tickets => "Checking valet tickets",
            Self::Key => "Checking a brass key",
            Self::Print => "Examining a photograph",
            Self::Recorder => "Switching off a recorder",
            Self::Piano => "Playing the grand piano",
        }
    }
}
#[derive(Debug, Deserialize)]
pub struct Role {
    pub role: String,
    pub action: Gesture,
    pub x: f32,
    pub z: f32,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Occasion {
    #[serde(default)]
    pub aliases: Vec<String>,
    pub title: String,
    pub place: String,
    pub seconds: f32,
    pub lead: f32,
    pub call: String,
    pub live: String,
    pub audience: String,
    pub guests: usize,
    pub tempo: Option<f32>,
    pub parts: Vec<Role>,
    #[serde(default)]
    pub needs_light: bool,
    #[serde(default)]
    pub opens_balcony: bool,
}
#[derive(Deserialize)]
pub struct Book {
    pub programs: BTreeMap<String, Programme>,
    pub events: BTreeMap<String, Occasion>,
}
pub static BOOK: LazyLock<Book> = LazyLock::new(|| {
    let b: Book = serde_json::from_str(include_str!("../../wedding/situations.json")).unwrap();
    for e in b.events.values() {
        assert!(place(&e.place).is_some() && e.seconds > 0. && !e.parts.is_empty());
        for r in &e.parts {
            role(&r.role);
        }
    }
    b
});
pub static MISSIONS: LazyLock<Vec<Mission>> = LazyLock::new(|| {
    let m: Vec<Mission> =
        serde_json::from_str(include_str!("../../wedding/missions.json")).unwrap();
    for mission in &m {
        if let Some(slot) = &mission.alignment_clue {
            let clue = &mission.clues[slot];
            assert!(
                !clue.contains("{who}"),
                "alignment must not reveal the answer"
            );
        }
        let prog = &BOOK.programs[&mission.program];
        assert!(prog.cues.iter().all(|c| place(c.location()).is_some()));
        if let Some(c) = &mission.confidence {
            role(&c.role);
            assert!(!c.topics.is_empty() && c.line.contains("{who}") && !c.request.is_empty());
        }
        if let Some(o) = &mission.opportunity {
            assert!(
                prog.cues
                    .iter()
                    .any(|c| c.id == o.during && c.event().seconds > o.after)
                    && place(&o.place).is_some()
                    && o.from.as_ref().is_none_or(|a| place(a).is_some())
            );
        }
    }
    m
});

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Prop {
    // Pointer identity survives moves, undo and index shifts. The unit value
    // keeps recipe equality and serialization independent of runtime identity.
    #[serde(skip)]
    pub(crate) instance: Arc<()>,
    // Inherited by native identity, never writable through a script.
    #[serde(skip)]
    pub(crate) support: Option<crate::interaction::Support>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) mechanism: Option<crate::mechanism::Mechanism>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) spotlight: Option<crate::spotlight::Rig>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) parked: Vec<crate::transit::Spec>,
    #[serde(
        default,
        skip_serializing_if = "crate::scenery_edit::Alteration::empty"
    )]
    pub finish: crate::scenery_edit::Alteration,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaches: Vec<Cut>,
    pub asset: String,
    #[serde(default)]
    pub house: bool,
    pub x: f32,
    pub z: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design: Option<dream_scenery::design::Design>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loose: Option<crate::dynamics::loose::LooseSpec>,
}
impl Prop {
    pub fn new(asset: &str, x: f32, z: f32) -> Self {
        Self {
            instance: Arc::new(()),
            support: None,
            mechanism: None,
            spotlight: None,
            parked: Vec::new(),
            asset: asset.into(),
            breaches: Vec::new(),
            finish: Default::default(),
            house: false,
            x,
            z,
            design: None,
            loose: None,
        }
    }
    /// Recipe equality omits runtime identity. Only the original object
    /// and handler may receive an already queued contact.
    pub(crate) fn same_contact(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.instance, &other.instance)
            && match (&self.mechanism, &other.mechanism) {
                (Some(a), Some(b)) => Arc::ptr_eq(&a.binding, &b.binding),
                (None, None) => true,
                _ => false,
            }
    }

    pub(crate) fn same_contacts(a: &[Self], b: &[Self]) -> bool {
        a.len() == b.len() && a.iter().zip(b).all(|(p, q)| p.same_contact(q))
    }

    /// Reuse physical state only for the same instance with unchanged geometry.
    pub(crate) fn same_body(&self, other: &Self) -> bool {
        self.finish == other.finish && self.same_rigid_body(other)
    }

    /// Keep a moving body's contact history and momentum through repainting.
    /// Only the pose, collider and physical recipe belong to the Jolt body.
    pub(crate) fn same_rigid_body(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.instance, &other.instance) && self.same_geometry(other)
    }

    pub(crate) fn same_geometry(&self, other: &Self) -> bool {
        self.asset == other.asset
            && self.house == other.house
            && self.at() == other.at()
            && self.finish.yaw == other.finish.yaw
            && self.finish.scale == other.finish.scale
            && self.finish.lift == other.finish.lift
            && self.breaches == other.breaches
            && self.design == other.design
            && self.loose == other.loose
    }
    pub fn name(&self) -> &str {
        self.design.as_ref().map_or(&self.asset, |d| &d.name)
    }
    pub fn at(&self) -> Vec2 {
        vec2(self.x, self.z)
    }
    pub fn extent(&self) -> f32 {
        match self.asset.as_str() {
            "dragon" => 1.9,
            "piano" => 1.58,
            "rangefinder" => 0.108,
            "car" | "fountain" | "table" => 1.34,
            "case" | "gift" | "lantern" | "candelabra" => 0.29,
            _ => 0.62,
        }
    }
    pub fn variant(&self, seed: u32) -> u32 {
        seed.wrapping_add_signed((self.x * 103.) as i32)
            .wrapping_add_signed((self.z * 73.) as i32)
    }
}
#[derive(Serialize)]
pub struct Screen {
    pub x: f32,
    pub z: f32,
    pub width: f32,
    pub depth: f32,
}
#[derive(Serialize)]
pub struct Dream {
    pub seed: u32,
    pub index: usize,
    pub answer: usize,
    pub witness: usize,
    pub screens: Vec<Screen>,
    pub scenery: Vec<Prop>,
    pub snow: f32,
}
impl Dream {
    pub fn new(seed: u32) -> Self {
        let mut state = seed;
        let mut next = |n: u32| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) % n
        };
        let index = seed as usize % MISSIONS.len();
        let answer = 2 + next(4) as usize;
        let theme = [
            ["candelabra", "obelisk"],
            ["obelisk", "throne"],
            ["throne", "candelabra"],
        ][next(3) as usize];
        let mut screens = vec![];
        let mut scenery = vec![Prop::new("piano", -3., -5. - dream_scenery::piano::STAND_Z)];
        for s in [-1., 1.] {
            for d in [-1., 1.] {
                screens.push(Screen {
                    x: s * (12. + next(3) as f32),
                    z: d * (3.25 + next(3) as f32 * 0.5),
                    width: 0.28,
                    depth: 2. + next(4) as f32 * 0.5,
                });
                scenery.push(Prop::new(theme[next(2) as usize], s * 8.9, d * 2.4));
                scenery.push(Prop::new(
                    "candelabra",
                    s * 3.75,
                    d * (2.7 + next(5) as f32 * 0.7).min(if s < 0. && d < 0. { 3.12 } else { 5.5 }),
                ));
            }
            scenery.push(Prop::new(
                if next(2) == 0 { "fountain" } else { "tree" },
                s * (4. + next(2) as f32),
                -12.25,
            ));
        }
        Self {
            seed,
            index,
            answer,
            witness: MISSIONS[index].witness_index,
            screens,
            scenery,
            snow: if next(3) == 0 { 0.58 } else { 0. },
        }
    }
    pub fn mission(&self) -> &'static Mission {
        &MISSIONS[self.index]
    }
    pub fn program(&self) -> &'static Programme {
        &BOOK.programs[&self.mission().program]
    }
    pub fn fill(&self, s: &str) -> String {
        let who = NAMES[self.answer];
        s.replace("{who}", who)
            .replace("{initial}", &who[..1])
            .replace("{last}", &who[who.len() - 2..])
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Cut {
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct FireSite {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Mood {
    #[serde(default)]
    pub environment: crate::environment::Environment,
    #[serde(default)]
    pub fixes: crate::scenery_edit::Edits,
    #[serde(skip)]
    pub origin: Option<&'static crate::environment::Environment>,
    pub gravity: f32,
    pub time_scale: f64,
    pub snow: f32,
    pub dark: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) spots: Vec<crate::spotlight::Cue>,
    pub balcony: bool,
    pub fire: bool,
    pub fire_site: Option<FireSite>,
    pub news: String,
    pub props: Vec<Prop>,
    pub removed: Vec<Prop>,
    pub cuts: Vec<Cut>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaches: Vec<crate::hotel::breach::Breach>,
}
impl Mood {
    pub fn weather(&self) -> crate::environment::Shower {
        self.environment
            .shower
            .unwrap_or(crate::environment::Shower {
                density: self.snow,
                ..Default::default()
            })
    }
    pub fn new(d: &Dream) -> Self {
        Self {
            environment: crate::environment::Environment::profile("hotel").clone(),
            fixes: Default::default(),
            origin: Some(crate::environment::Environment::profile("hotel")),
            gravity: 1.,
            time_scale: 1.,
            snow: d.snow,
            dark: false,
            spots: Vec::new(),
            balcony: false,
            fire: false,
            fire_site: None,
            news: String::new(),
            props: d
                .scenery
                .iter()
                .cloned()
                .map(|p| Prop { house: true, ..p })
                .collect(),
            removed: vec![],
            cuts: vec![],
            breaches: vec![],
        }
    }
}
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Edit {
    Affect {
        who: String,
        effect: crate::life::Effect,
    },
    Stasis {
        who: String,
        mode: crate::life::StasisMode,
    },
    Wield {
        blueprint: Box<crate::equipment::Blueprint>,
    },
    Equip {
        tool: Option<crate::equipment::Tool>,
    },
    Tip {
        x: Option<f32>,
        z: Option<f32>,
    },
    Soak {
        x: f32,
        z: f32,
        radius: f32,
    },
    Launch {
        payload: Box<crate::flight::Payload>,
    },
    Blast {
        wave: crate::flight::Wave,
    },
    Impulse {
        push: crate::flight::Impulse,
    },
    Fracture {
        x: f32,
        y: f32,
        z: f32,
        radius: f32,
    },
    Ignite {
        normal: Option<[f32; 3]>,
        x: f32,
        z: f32,
        y: f32,
    },
    Extinguish,
    RestoreCandles,
    Hem {
        torn: bool,
    },
    Film {
        jammed: bool,
    },
    Roam {
        target: String,
        x: Option<f32>,
        z: Option<f32>,
        water: bool,
    },
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Move {
    pub who: String,
    #[serde(rename = "where")]
    pub destination: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Direction {
    /// Only the simulation can reserve the floor for a released order.
    #[serde(skip)]
    pub queued: bool,
    pub op: String,
    pub id: String,
    pub place: Option<String>,
    pub seconds: Option<f32>,
}
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Railway {
    Hold,
    Delay { seconds: u32 },
    Depart { seconds: u32 },
}
impl Railway {
    pub fn order(&self) -> dream_layers::Departure {
        use dream_layers::Departure;
        match *self {
            Self::Hold => Departure::Hold,
            Self::Delay { seconds } => Departure::Delay(seconds),
            Self::Depart { seconds } => Departure::DepartIn(seconds),
        }
    }
}
/// Only the native survey can authorize a placement. A deferred rule has
/// checked its recipes, but its placeholder pivots occupy no space yet.
#[derive(Default, Debug)]
pub(crate) enum Placement {
    #[default]
    Explicit,
    Pending(Vec<usize>),
    Fitted,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    #[serde(skip)]
    pub(crate) placement: Placement,
    pub w: Mood,
    pub edits: Vec<Edit>,
    pub moves: Vec<Move>,
    pub direction: Option<Direction>,
    pub train: Option<Railway>,
    pub picture: Option<dream_layers::Method>,
    pub lamp: Option<bool>,
    pub deferred: Option<Vec<crate::queue::Plan>>,
}
pub const RULE_BYTES: usize = 12 * 1024;

fn js_data(value: String) -> Result<String> {
    Ok(format!("JSON.parse({})", serde_json::to_string(&value)?))
}

/// Source for a single snapshot. Every call to eval starts in a new
/// QuickJS realm, including surveys and rehearsals of a model's controls.
pub(crate) struct Realm {
    context: String,
}
impl Realm {
    pub(crate) fn new(
        old: &Mood,
        scene: Option<&crate::game::Game>,
        aim: Option<&crate::persona::Aim>,
    ) -> Result<Self> {
        // Parse large numeric fields as data, not thousands of JavaScript
        // literals. The initial profile is parsed only when an order resets it.
        let init = js_data(serde_json::to_string(old)?)?;
        let origin = js_data(serde_json::to_string(
            old.origin.unwrap_or(&old.environment),
        )?)?;
        let dream = js_data(serde_json::to_string(&scene.map(|g| g.rule_context(old, aim)))?)?;
        Ok(Self {
            context: format!(
                "const INITIAL={init};const dream={dream};function resetEnvironment(){{w.environment={origin};}}\n"
            ),
        })
    }
    pub(crate) fn eval(&self, lots: &str, sites: &str, code: &str) -> Result<Vec<u8>> {
        native::evaluate_scene(
            format!(
                "{}const lotSurvey={lots};\nconst siteSurvey={sites};",
                self.context
            ),
            code,
        )
    }
}

impl Change {
    #[cfg(test)]
    pub fn parse(old: &Mood, code: &str) -> Result<Self> {
        Self::evaluate(old, code, false, None, None)
    }
    // A future action can undo an earlier queued effect. "Lights on" is
    // still a useful plan while the lights are currently on.
    pub fn evaluate(
        old: &Mood,
        code: &str,
        preparing: bool,
        scene: Option<&crate::game::Game>,
        aim: Option<&crate::persona::Aim>,
    ) -> Result<Self> {
        Self::run(old, code, preparing, scene, aim, false).map(|(change, _)| change)
    }

    // A second hit in a blizzard still produces frost at the new contact.
    // Track writes, not substrings in JavaScript: reading a snowy world or
    // taking a different conditional branch must not create an ice front.
    pub(crate) fn at_contact(
        game: &crate::game::Game,
        code: &str,
        solid: bool,
    ) -> Result<(Self, bool)> {
        Self::run(&game.mood, code, false, Some(game), None, solid)
    }

    fn run(
        old: &Mood,
        code: &str,
        preparing: bool,
        scene: Option<&crate::game::Game>,
        aim: Option<&crate::persona::Aim>,
        solid_impact: bool,
    ) -> Result<(Self, bool)> {
        ensure!(
            code.len() <= RULE_BYTES && !code.contains('\0'),
            "Rule too long"
        );
        let realm = Realm::new(old, scene, aim)?;
        // A map function can share a rule with terrain, settlement and landmark
        // changes. Discover the final lots first, then replay once in a fresh
        // realm with only the requested groups. No JS callbacks leave the realm.
        let evaluate = |lots: &str, sites: &str| {
            realm.eval(lots,sites,&format!(
                "(()=>{{{code}\n}})();poseBuilds();mounts.finish();JSON.stringify(lotRequests.size?[[...lotRequests],w.environment.landscape]:{{change:{{w,moves,edits,direction,train,picture,lamp,deferred}},origins:propOrigins(),castSnow,plots:localBuilds.map(buildSite)}},finiteNumber)"
            ))
        };
        let mut lot_data = String::from("null");
        let mut bytes = evaluate(&lot_data, "null")?;
        let mut expected = None;
        if bytes.starts_with(b"[") {
            use dream_scenery::vista::{Landscape, OUTSIDE};
            let g = scene.context("outsideEach needs the active landscape.")?;
            let (seed, site) = (g.hotel.seed, g.hotel.footprint_site());
            let (kinds, mut recipe): (Vec<String>, Landscape) = serde_json::from_slice(&bytes)?;
            recipe.districts.clear();
            let mut lots = BTreeMap::new();
            for kind in kinds {
                ensure!(
                    OUTSIDE.contains(&kind.as_str()),
                    "Use a group for outsideEach."
                );
                lots.insert(kind, Vec::new());
            }
            let view =
                crate::environment::survey(seed, site, &recipe).map_err(anyhow::Error::msg)?;
            for p in &view.parcels {
                if let Some(rows) = lots.get_mut(p.kind) {
                    rows.push((
                        p.key,
                        p.base.x,
                        p.base.y,
                        p.center.y - p.half.y,
                        2. * p.half.y,
                    ));
                }
            }
            for rows in lots.values_mut() {
                rows.sort_unstable_by_key(|p| p.0);
            }
            lot_data = js_data(serde_json::to_string(&lots)?)?;
            bytes = evaluate(&lot_data, "null")?;
            expected = Some(recipe);
        }
        #[derive(Deserialize)]
        struct Evaluated {
            change: Change,
            origins: Vec<(Option<usize>, bool)>,
            #[serde(rename = "castSnow")]
            cast_snow: bool,
            plots: Vec<crate::interaction::Plot>,
        }
        let decode = |b: &[u8]| {
            serde_json::from_slice::<Evaluated>(b)
                .map_err(|e| anyhow::anyhow!("Invalid world rule: {e}"))
        };
        let mut result = decode(&bytes)?;
        let mut seats = Vec::new();
        let slots: Vec<_> = result.plots.iter().map(|b| b.slot).collect();
        if !result.plots.is_empty() {
            // Run the same rule with resolved pivots. The first pass is a
            // survey only. Never commit its edits, timers or event handlers.
            let game = scene.context("buildHere needs a live room.")?;
            let coords = game.find_builds(
                aim,
                &result.change.w,
                &result.plots,
                &result.origins,
                preparing,
            )?;
            let points: Vec<_> = coords.iter().map(|site| site.at.to_array()).collect();
            let sites = js_data(serde_json::to_string(&points)?)?;
            let next = decode(&evaluate(&lot_data, &sites)?)?;
            ensure!(
                game.same_reservations(
                    &result.change.w.environment.motion,
                    &next.change.w.environment.motion,
                    &slots,
                ) && next.plots == result.plots
                    && next.origins == result.origins
                    && slots.iter().zip(&coords).all(|(&slot, site)| {
                        let at = site.at;
                        let before = &result.change.w.props[slot];
                        let mut finish = before.finish.clone();
                        if at.y != 0. {
                            finish.lift = Some(at.y);
                        }
                        next.change.w.props.get(slot).is_some_and(|p| {
                            crate::transit::Spec::mounts_follow(
                                slot,
                                at,
                                &result.change.w.environment.motion,
                                &next.change.w.environment.motion,
                            ) && p.asset == before.asset
                                && p.house == before.house
                                && p.design == before.design
                                && p.loose == before.loose
                                && p.finish == finish
                                && p.at() == vec2(at.x, at.z)
                        })
                    }),
                "Keep each buildHere design, orientation and anchor fixed during placement. Use resolved coordinates only for follow-up actions."
            );
            seats = coords;
            result = next;
            result.change.placement = if preparing {
                Placement::Pending(slots.clone())
            } else {
                Placement::Fitted
            };
        }
        let Evaluated {
            change: mut v,
            origins,
            cast_snow,
            plots: _,
        } = result;
        // A rule may insert the same JS reference twice. Only one resulting
        // prop can inherit the original instance.
        let mut before: Vec<_> = old.props.iter().chain(&old.removed).map(Some).collect();
        for (p, (slot, bound)) in v.w.props.iter_mut().chain(&mut v.w.removed).zip(origins) {
            let original = slot.and_then(|i| before.get_mut(i)).and_then(Option::take);
            let same = original.filter(|old| old.asset == p.asset);
            let fall = same.and_then(|old| old.finish.fall);
            ensure!(
                p.finish.fall.is_none() || p.finish.fall == fall,
                "Use impulse or blast to move a seat."
            );
            // Explicit relocation sets the new floor pivot, without a
            // second translation by the earlier skid.
            p.finish.fall = fall.filter(|_| same.is_some_and(|old| old.at() == p.at()));
            let spill = same.and_then(|old| old.finish.spill.as_ref());
            ensure!(
                p.finish.spill.is_none() || p.finish.spill.as_ref() == spill,
                "Use impulse or blast to scatter a table."
            );
            // Clearing a prop's finish doesn't replace its physical contents.
            p.finish.spill = spill.cloned();
            if let Some(original) = same {
                p.instance = original.instance.clone();
                p.support = original.support.clone();
                if bound
                    && let (Some(next), Some(previous)) = (&mut p.mechanism, &original.mechanism)
                {
                    next.inherit_binding(previous);
                }
            }
        }
        if let Some(recipe) = expected {
            let mut result = v.w.environment.landscape.clone();
            result.districts.clear();
            ensure!(
                recipe == result,
                "Use a deterministic map and return only a patch or null from outsideEach."
            );
        }
        // Scripts can rearrange or discard existing walls, but impact records
        // are authored only by native geometric projection. History bypasses
        // this ownership check and validates the restored state separately.
        crate::hotel::breach::check_script(old, &v.w)?;
        for (id, patch) in &v.w.fixes {
            ensure!(
                patch.fall.is_none() || patch.fall == old.fixes.get(id).and_then(|p| p.fall),
                "Use impulse or blast to move a seat."
            );
            ensure!(
                patch.spill.is_none()
                    || patch.spill.as_ref() == old.fixes.get(id).and_then(|p| p.spill.as_ref()),
                "Use impulse or blast to scatter a table."
            );
        }
        if let Some(game) = scene {
            crate::interaction::carry_supported(game, old, &mut v.w, &slots, seats)?;
        }
        v.w.origin = old.origin;
        let snow = v.w.weather().snow();
        let frost = solid_impact && snow > 0. && (cast_snow || snow > old.weather().snow());
        // Immediate placements have already meshed every surveyed recipe and
        // checked exact design equality against the replay. A queued edit
        // deliberately skips that survey until release.
        let checked = if matches!(v.placement, Placement::Fitted) {
            slots.as_slice()
        } else {
            &[]
        };
        Ok((
            v.validate_after_survey(old, preparing || frost, checked)?,
            frost,
        ))
    }

    pub(crate) fn validated(self, old: &Mood, preparing: bool) -> Result<Self> {
        self.validate_after_survey(old, preparing, &[])
    }

    fn validate_after_survey(self, old: &Mood, preparing: bool, checked: &[usize]) -> Result<Self> {
        let mut v = self;
        let w = &v.w;
        w.environment.validate().map_err(anyhow::Error::msg)?;
        crate::hotel::breach::validate(w)?;
        ensure!(
            w.fixes.len() <= FIXTURE_LIMIT,
            "Too many fixture edits. Use a group selector."
        );
        for (key, value) in &w.fixes {
            ensure!(
                !value.empty() && (1..=64).contains(&key.len()),
                "Use a fixture name and an edit."
            );
            value.validate().map_err(anyhow::Error::msg)?;
        }
        ensure!(
            (0.05..=3.).contains(&w.time_scale),
            "Time scale must be between 0.05× and 3×. Use 1 for normal speed."
        );
        ensure!(
            (0.0..=4.).contains(&w.gravity)
                && (0.0..=1.).contains(&w.snow)
                && w.news.chars().count() <= 190,
            "Invalid gravity, weather or announcement"
        );
        ensure!(
            w.fire == old.fire && w.fire_site == old.fire_site,
            "Use ignite or extinguish"
        );
        ensure!(
            w.props.len() <= 60
                && w.removed.len() <= 60
                && w.cuts.len() <= 24
                && v.moves.len() <= 16
                && v.edits.len() <= 12,
            "Too many simultaneous changes"
        );
        ensure!(
            w.cuts.iter().all(|c| c.x.abs() <= 3.
                && (0.0..=3.).contains(&c.y)
                && (0.1..=5.).contains(&c.radius)),
            "Invalid cut in the garage partition"
        );
        let inside = |x: f32, z: f32| x.abs() < 24. && z.abs() < 17.;
        crate::spotlight::validate(w)?;
        crate::mechanism::validate(old, w)?;
        ensure!(
            w.props.iter().all(|p| p.parked.is_empty()),
            "Active props cannot contain parked motion."
        );
        if w.removed.iter().any(|p| !p.parked.is_empty()) {
            // Parked meshes still enter the JS snapshot on every edit.
            let mut bytes = serde_json::to_vec(&w.environment.motion)?.len();
            for p in w.removed.iter().filter(|p| !p.parked.is_empty()) {
                crate::transit::validate(&p.parked).map_err(anyhow::Error::msg)?;
                bytes += serde_json::to_vec(&p.parked)?.len();
                ensure!(
                    bytes <= crate::transit::MOTION_BYTES,
                    "Active and removed moving designs together exceed 384 KiB. Simplify the geometry."
                );
            }
        }
        for m in &w.environment.motion {
            m.validate_mount(&w.props)?;
        }
        let mut designed = 0;
        for (slot, p) in w.props.iter().chain(&w.removed).enumerate() {
            ensure!(inside(p.x, p.z), "Place objects inside the scene");
            p.finish
                .validate_prop(&p.asset)
                .map_err(anyhow::Error::msg)?;
            match (&*p.asset, &p.design) {
                ("custom", Some(spec)) => {
                    designed += 1;
                    ensure!(
                        designed <= 4,
                        "Four custom designs fit in one layer, including removed items. Clear an old design first."
                    );
                    // Surveyed and committed geometry has already passed every
                    // craft limit. A finish, movement or undo keeps that proof
                    // only while this very prop still owns the exact design.
                    let original = old.props.iter().chain(&old.removed).find(|before| {
                        Arc::ptr_eq(&p.instance, &before.instance)
                            && before.asset == p.asset
                            && before.design.as_ref() == Some(spec)
                    });
                    if !checked.contains(&slot) && original.is_none() {
                        spec.validate_craft().map_err(|reason| {
                            let (list, index) = if slot < w.props.len() {
                                ("props", slot)
                            } else {
                                ("removed", slot - w.props.len())
                            };
                            anyhow::anyhow!("w.{list}[{index}].design — {reason}")
                        })?;
                    }
                    if p.loose.is_some()
                        && !original.is_some_and(|before| {
                            p.same_body(before) && before.parked.is_empty() == p.parked.is_empty()
                        })
                    {
                        crate::dynamics::loose::validate_custom_loose(p)?;
                    }
                }
                (asset, None) if ASSETS.contains(&asset) => {
                    ensure!(
                        p.loose.is_none(),
                        "Use loose() only on a craft() or buildHere() prop."
                    );
                }
                _ => anyhow::bail!("Use create for a catalog item or craft for a new design"),
            }
        }
        let dragons: Vec<_> = w.props.iter().filter(|p| p.asset == "dragon").collect();
        ensure!(
            dragons.len() <= 3
                && dragons
                    .iter()
                    .enumerate()
                    .all(|(i, a)| dragons[..i].iter().all(|b| a.at().distance(b.at()) >= 7.)),
            "Leave space for the wings"
        );
        ensure!(
            v.edits
                .iter()
                .filter(|e| matches!(e, Edit::Film { .. }))
                .count()
                <= 1,
            "Use one film change per edit."
        );
        for e in &v.edits {
            ensure!(
                match *e {
                    Edit::Roam {
                        ref target, x, z, ..
                    } =>
                        !target.is_empty()
                            && target.len() <= 64
                            && (x.is_none() && z.is_none()
                                || x.zip(z)
                                    .is_some_and(|(x, z)| x.is_finite() && z.is_finite())),
                    Edit::Affect { ref who, .. } | Edit::Stasis { ref who, .. } => {
                        (1..=64).contains(&who.trim().len())
                    }
                    Edit::Wield { .. }
                    | Edit::Equip { .. }
                    | Edit::Tip { x: None, z: None }
                    | Edit::Extinguish
                    | Edit::RestoreCandles
                    | Edit::Hem { .. }
                    | Edit::Film { .. } => true,
                    Edit::Tip {
                        x: Some(x),
                        z: Some(z),
                    } => inside(x, z),
                    Edit::Tip { .. } => false,
                    Edit::Soak { x, z, radius } => inside(x, z) && (0.1..=24.).contains(&radius),
                    Edit::Launch { ref payload } => {
                        payload.check()?;
                        true
                    }
                    Edit::Blast { ref wave } => wave.valid(),
                    Edit::Impulse { ref push } => {
                        push.check()?;
                        true
                    }
                    Edit::Fracture { x, y, z, radius } =>
                        x.abs() <= 32.
                            && z.abs() <= 25.
                            && (-8.0..=16.).contains(&y)
                            && (0.08..=8.).contains(&radius),
                    Edit::Ignite { x, z, y, normal } =>
                        x.abs() <= 200.
                            && z.abs() <= 200.
                            && y.abs() <= 200.
                            && normal
                                .is_none_or(|n| n.iter().all(|c| c.is_finite() && c.abs() <= 1.01)),
                },
                "Invalid target or physical change"
            );
        }
        for m in &v.moves {
            ensure!(
                (NAMES.contains(&m.who.as_str())
                    || ["crowd", "everyone", "couple"].contains(&m.who.as_str()))
                    && (place(&m.destination).is_some()
                        || crate::journey::SCRIPT
                            .platform
                            .places
                            .contains_key(&m.destination)
                        || crate::journey::SCRIPT
                            .archive
                            .places
                            .contains_key(&m.destination)),
                "Unknown person or place"
            );
        }
        if let Some(d) = &v.direction {
            ensure!(
                ["stage", "cancel", "postpone"].contains(&d.op.as_str())
                    && BOOK.events.contains_key(&d.id)
                    && d.place.as_ref().is_none_or(|s| place(s).is_some())
                    && (d.op != "postpone" || (1.0..=240.).contains(&d.seconds.unwrap_or(0.))),
                "Unknown event or invalid timing"
            );
        }
        // Reordering props or adding an identity transform is invisible.
        // Neither should alter the removal stack or displace a real undo.
        // Canonicalize only the original instances. A replacement with
        // identical geometry must not inherit contacts from the old one.
        if w.props.len() == old.props.len() {
            let slots = w
                .props
                .iter()
                .map(|p| {
                    old.props.iter().position(|q| {
                        q.same_contact(p)
                            && q.asset == p.asset
                            && q.house == p.house
                            && q.breaches == p.breaches
                            && q.design == p.design
                            && q.loose == p.loose
                            && q.at() == p.at()
                            && q.mechanism == p.mechanism
                            && q.spotlight == p.spotlight
                            && q.support == p.support
                            && q.finish.same_prop_style(&p.finish)
                    })
                })
                .collect::<Option<Vec<_>>>();
            if let Some(slots) = slots {
                // The JS mount indices refer to the submitted ordering.
                for m in &mut v.w.environment.motion {
                    m.remap_mount(&slots);
                }
                v.w.props.clone_from(&old.props);
                // Restoring the removal order must not undo a fixture
                // carrying its stored children (including parked drives).
                // The fixture can move with no change to the active list.
                let mut submitted = std::mem::take(&mut v.w.removed);
                v.w.removed.clone_from(&old.removed);
                for p in &mut v.w.removed {
                    if p.support.is_some()
                        && let Some(q) = submitted.iter_mut().find(|q| p.same_contact(q))
                    {
                        std::mem::swap(p, q);
                    }
                }
            }
        }
        if v.deferred.is_some() {
            ensure!(!preparing, "A queued effect cannot schedule another rule.");
        } else {
            ensure!(preparing || v.changes(old), "No visible change");
        }
        // Never construct native meshes in the deserializer. Validate
        // aggregate limits before spending work on even the first device.
        let mut hands = v
            .edits
            .iter_mut()
            .filter(|e| matches!(e, Edit::Equip { .. } | Edit::Wield { .. }));
        if let Some(hand) = hands.next() {
            ensure!(
                hands.next().is_none(),
                "Equip or design just one tool at a time."
            );
            if let Edit::Wield { blueprint } = hand {
                blueprint.prepared = Some(blueprint.build()?);
            }
        }
        Ok(v)
    }

    pub(crate) fn changes(&self, old: &Mood) -> bool {
        &self.w != old
            || !Prop::same_contacts(&self.w.props, &old.props)
            || !Prop::same_contacts(&self.w.removed, &old.removed)
            || !self.edits.is_empty()
            || !self.moves.is_empty()
            || self.direction.is_some()
            || self.train.is_some()
            || self.picture.is_some()
            || self.lamp.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn craft_rejections_identify_flattened_parts_without_echoing_the_rule() {
        let w = Mood::new(&Dream::new(42));
        let err = Change::parse(
            &w,
            "craft('private label',0,0,[box('wood',[0,0.5,0],[1,1,1]),[box('ink',[0,0,0],[1,1,1],0)]])",
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains(&format!("w.props[{}].design", w.props.len())),
            "{err}"
        );
        assert!(
            err.contains("parts[1] box") && err.contains("min Y -0.5000 m"),
            "{err}"
        );
        assert!(!err.contains("private label") && !err.contains("craft("));
        let err = Change::parse(
            &w,
            "craft('dense',0,0,Array(4).fill(sheet('wood',grid(24,24,(u,v)=>[u,v,0]))))",
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("bytes (limit 24576)"), "{err}");
    }

    #[test]
    fn real_rules_and_seed() {
        let d = Dream::new(42);
        let w = Mood::new(&d);
        let c=Change::parse(&w,"w.gravity=.2; carve(); create('gift',5,0); fallCandle(); stage('dance','garden'); gather('Omar','bar')").unwrap();
        assert_eq!(c.w.gravity, 0.2);
        assert_eq!(c.w.cuts.len(), 1);
        assert_eq!(c.w.props.len(), w.props.len() + 1);
        assert_eq!(c.moves.len(), 1);
        assert_eq!(c.direction.unwrap().id, "dance");
        for invalid in [
            "w.fire=true",
            "w.snow=9",
            "create('unknown',2,1)",
            "stage('dance','moon')",
            "postpone('toast',-4)",
            "soak(0,1,-2)",
            "carve(10)",
            "gather('nobody','garage')",
            "w.gravity=Infinity",
            "while(true){}",
        ] {
            assert!(Change::parse(&w, invalid).is_err(), "{invalid}");
        }
        assert_eq!(Dream::new(1737325).program().seconds, 270);
        for seed in 0..100 {
            let d = Dream::new(seed);
            assert!(d.fill(&d.mission().witness).contains(NAMES[d.answer]));
        }
    }
}
