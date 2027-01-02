//! The authored schedule, role bindings and both original seed streams.
use crate::native;
use anyhow::{Context, Result, ensure};
use glam::{Vec2, vec2};
use serde::{Deserialize, Serialize};
use std::{
    cell::OnceCell,
    collections::{BTreeMap, HashSet},
    ffi::{c_char, c_void},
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
pub(crate) const KITCHEN: Vec2 = vec2(-17., 0.);
pub(crate) const SUITES: Vec2 = vec2(17., 0.);
pub const PLACES: [(&str, Vec2); 9] = [
    ("ballroom", vec2(0., 0.)),
    ("toast", vec2(0., -5.)),
    ("garden", vec2(0., -13.)),
    ("kitchen", KITCHEN),
    ("suites", SUITES),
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
            }
        } else {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
            Self {
                wardrobe: root.join("wedding/anatomy/Wardrobe"),
                materials: root.join("wedding/materials"),
            }
        };
        for path in [&dirs.wardrobe, &dirs.materials] {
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
    Vows,
}
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Endings {
    #[serde(default)]
    pub won: String,
    #[serde(default)]
    pub collapsed: String,
    #[serde(default)]
    pub timeout: String,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mission {
    pub title: String,
    #[serde(default)]
    pub inception: Option<InceptionMission>,
    #[serde(default)]
    pub cover: Cover,
    pub question: String,
    #[serde(default)]
    pub memories: Option<std::collections::BTreeMap<String, crate::memory::Clues>>,
    pub intro: String,
    pub lead: String,
    #[serde(default)]
    pub endings: Endings,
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
pub struct InceptionMission {
    pub target: String,
    pub thesis: String,
    pub anchor: String,
    pub decision: String,
}
impl InceptionMission {
    pub fn host(&self) -> usize {
        NAMES
            .iter()
            .position(|&n| n == self.target)
            .expect("unknown dreamer")
    }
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
#[cfg(test)]
impl Programme {
    pub fn at(&self, id: &str) -> f32 {
        self.cues.iter().find(|c| c.id == id).unwrap().at
    }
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
    Sit,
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
            Self::Sit => "Seated at dinner",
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
        if let Some(idea) = &mission.inception {
            let confidence = mission
                .confidence
                .as_ref()
                .expect("inception needs an anchor");
            assert_eq!(idea.host(), role(&confidence.role));
            assert!(
                !(2..=5).contains(&idea.host()),
                "the dreamer cannot be an accusation target"
            );
            assert!(mission.memories.is_some() && !mission.clues.is_empty());
            assert!(
                !idea.thesis.is_empty() && !idea.anchor.is_empty() && !idea.decision.is_empty()
            );
            assert!(mission.endings.won.contains(&idea.decision));
            assert!(!mission.witness.contains("{who}"));
            assert!(mission.clues.values().all(|line| !line.contains("{who}")));
        }
        if let Some(clues) = &mission.memories {
            for host in NAMES {
                assert!(
                    clues.contains_key(host),
                    "{} needs a keepsake for {host}",
                    mission.title
                );
            }
        }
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

/// Cached validated metrics for a custom prop's `Design`. Never serialized or
/// deserialized from JS, and ignored by `PartialEq` so caching never alters
/// recipe/history equality checks.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct CachedCraftMetrics(Option<dream_scenery::design::CraftMetrics>);

impl CachedCraftMetrics {
    pub(crate) fn get(self) -> Option<dream_scenery::design::CraftMetrics> {
        self.0
    }
    pub(crate) fn set(&mut self, metrics: dream_scenery::design::CraftMetrics) {
        self.0 = Some(metrics);
    }
}

impl PartialEq for CachedCraftMetrics {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

// Bounded layer cost policy for custom designs (active + removed together).
// Preserves the exact aggregate ceiling of 4 full-budget heavy designs while
// allowing groups of up to 12 small designs (e.g. 10 tipping pieces + 2 heavy).
pub(crate) const MAX_CUSTOM_DESIGNS: usize = 12;
pub(crate) const MAX_HEAVY_DESIGNS: usize = 4;
pub(crate) const MAX_INDEPENDENT_PLACEMENTS: usize = 4;
pub(crate) const MAX_GROUP_ITEMS: usize = 12;
pub(crate) const LAYER_DESIGN_BUDGET_UNITS: usize = 24;
pub(crate) const SMALL_DESIGN_UNITS: usize = 1;
pub(crate) const HEAVY_DESIGN_UNITS: usize = 6;

// A custom design qualifies as small only when all four actual dimensions stay compact.
pub(crate) const SMALL_MAX_BYTES: usize = 4 * 1024;
pub(crate) const SMALL_MAX_PARTS: usize = 12;
pub(crate) const SMALL_MAX_COPIES: usize = 32;
pub(crate) const SMALL_MAX_TRIANGLES: usize = 8_000;

// Aggregate ceilings match the old 4-design maximum workload exactly.
pub(crate) const LAYER_MAX_DESIGN_BYTES: usize = 4 * dream_scenery::design::MAX_BYTES;
pub(crate) const LAYER_MAX_DESIGN_PARTS: usize = 4 * dream_scenery::design::MAX_PARTS;
pub(crate) const LAYER_MAX_DESIGN_COPIES: usize = 4 * dream_scenery::design::MAX_COPIES;
pub(crate) const LAYER_MAX_DESIGN_TRIANGLES: usize = 4 * dream_scenery::design::MAX_TRIANGLES;

// Aggregate loose custom body caps (active + removed) preserve the 4-loose
// triangle/part workload while supporting up to 12 simple loose Jolt bodies.
pub(crate) const LAYER_MAX_LOOSE_CUSTOM: usize = 12;
pub(crate) const LAYER_MAX_LOOSE_PARTS: usize = 4 * crate::dynamics::loose::MAX_PARTS;
pub(crate) const LAYER_MAX_LOOSE_TRIANGLES: usize = 4 * crate::dynamics::loose::MAX_TRIANGLES;

#[derive(Default, Debug, Clone, Copy)]
pub(crate) struct LayerDesignBudget {
    pub count: usize,
    pub heavy: usize,
    pub units: usize,
    pub bytes: usize,
    pub parts: usize,
    pub copies: usize,
    pub triangles: usize,
    pub loose_count: usize,
    pub loose_parts: usize,
    pub loose_triangles: usize,
}

impl LayerDesignBudget {
    pub(crate) fn is_small(m: dream_scenery::design::CraftMetrics) -> bool {
        m.bytes <= SMALL_MAX_BYTES
            && m.parts <= SMALL_MAX_PARTS
            && m.copies <= SMALL_MAX_COPIES
            && m.triangles <= SMALL_MAX_TRIANGLES
    }

    /// Cheap zero-mesh pre-check across active and removed props to reject
    /// clearly oversized or untrusted layers before surveying or meshing.
    pub(crate) fn precheck_mood(w: &Mood) -> Result<()> {
        ensure!(
            w.props.len() <= 60 && w.removed.len() <= 60,
            "Too many simultaneous changes"
        );
        let mut count = 0usize;
        let mut known_heavy = 0usize;
        let mut parts = 0usize;
        let mut copies = 0usize;
        let mut loose_count = 0usize;
        let mut loose_parts = 0usize;
        for p in w.props.iter().chain(&w.removed) {
            // Survey also sees non-plot props. Never let a design hidden
            // under a catalog name reach the geometry builder uncharged.
            ensure!(
                (p.asset == "custom") == p.design.is_some(),
                "Use create for a catalog item or craft for a new design"
            );
            if let Some(spec) = &p.design {
                count += 1;
                ensure!(
                    count <= MAX_CUSTOM_DESIGNS,
                    "At most {MAX_CUSTOM_DESIGNS} custom designs fit in one layer, including removed items. Clear an old design first."
                );
                let p_parts = spec.parts.len();
                let p_copies = spec.copy_count();
                parts = parts.saturating_add(p_parts);
                copies = copies.saturating_add(p_copies);
                if p_parts > SMALL_MAX_PARTS || p_copies > SMALL_MAX_COPIES {
                    known_heavy += 1;
                }
                if p.loose.is_some() {
                    loose_count += 1;
                    loose_parts = loose_parts.saturating_add(p_parts);
                    ensure!(
                        loose_count <= LAYER_MAX_LOOSE_CUSTOM,
                        "At most {LAYER_MAX_LOOSE_CUSTOM} loose custom designs fit in one layer, including removed items."
                    );
                }
            }
        }
        if count > 1 {
            ensure!(
                known_heavy <= MAX_HEAVY_DESIGNS,
                "At most {MAX_HEAVY_DESIGNS} heavy custom designs fit in one layer, including removed items. Simplify or clear an old design first."
            );
            let min_units =
                known_heavy * HEAVY_DESIGN_UNITS + (count - known_heavy) * SMALL_DESIGN_UNITS;
            ensure!(
                min_units <= LAYER_DESIGN_BUDGET_UNITS,
                "Custom designs exceed this layer's complexity budget (at most {MAX_HEAVY_DESIGNS} heavy designs, or up to {MAX_CUSTOM_DESIGNS} small designs, including removed items). Simplify or clear an old design first."
            );
            ensure!(
                parts <= LAYER_MAX_DESIGN_PARTS,
                "Custom designs together exceed {LAYER_MAX_DESIGN_PARTS} parts across this layer, including removed items ({parts} parts). Simplify or clear an old design first."
            );
            ensure!(
                copies <= LAYER_MAX_DESIGN_COPIES,
                "Custom designs together exceed {LAYER_MAX_DESIGN_COPIES} repeated copies across this layer, including removed items ({copies} copies). Reduce repeats or clear an old design first."
            );
            ensure!(
                loose_parts <= LAYER_MAX_LOOSE_PARTS,
                "Loose custom designs together exceed {LAYER_MAX_LOOSE_PARTS} parts across this layer, including removed items ({loose_parts} parts). Simplify or clear a loose design first."
            );
        }
        Ok(())
    }

    pub(crate) fn add(
        &mut self,
        m: dream_scenery::design::CraftMetrics,
        loose: bool,
    ) -> Result<()> {
        self.count += 1;
        ensure!(
            self.count <= MAX_CUSTOM_DESIGNS,
            "At most {MAX_CUSTOM_DESIGNS} custom designs fit in one layer, including removed items. Clear an old design first."
        );
        let heavy = !Self::is_small(m);
        if heavy {
            self.heavy += 1;
            ensure!(
                self.heavy <= MAX_HEAVY_DESIGNS,
                "At most {MAX_HEAVY_DESIGNS} heavy custom designs fit in one layer, including removed items. Simplify or clear an old design first."
            );
        }
        self.units += if heavy {
            HEAVY_DESIGN_UNITS
        } else {
            SMALL_DESIGN_UNITS
        };
        ensure!(
            self.units <= LAYER_DESIGN_BUDGET_UNITS,
            "Custom designs exceed this layer's complexity budget ({}/{} units: {} heavy, {} small, including removed items). Simplify or clear an old design first.",
            self.units,
            LAYER_DESIGN_BUDGET_UNITS,
            self.heavy,
            self.count - self.heavy
        );
        self.bytes = self.bytes.saturating_add(m.bytes);
        ensure!(
            self.bytes <= LAYER_MAX_DESIGN_BYTES,
            "Custom designs together exceed 96 KiB across this layer, including removed items ({} bytes, limit {LAYER_MAX_DESIGN_BYTES}). Simplify or clear an old design first.",
            self.bytes
        );
        self.parts = self.parts.saturating_add(m.parts);
        ensure!(
            self.parts <= LAYER_MAX_DESIGN_PARTS,
            "Custom designs together exceed {LAYER_MAX_DESIGN_PARTS} parts across this layer, including removed items ({} parts). Simplify or clear an old design first.",
            self.parts
        );
        self.copies = self.copies.saturating_add(m.copies);
        ensure!(
            self.copies <= LAYER_MAX_DESIGN_COPIES,
            "Custom designs together exceed {LAYER_MAX_DESIGN_COPIES} repeated copies across this layer, including removed items ({} copies). Reduce repeats or clear an old design first.",
            self.copies
        );
        self.triangles = self.triangles.saturating_add(m.triangles);
        ensure!(
            self.triangles <= LAYER_MAX_DESIGN_TRIANGLES,
            "Custom designs together exceed {LAYER_MAX_DESIGN_TRIANGLES} triangles across this layer, including removed items ({} triangles). Simplify or clear an old design first.",
            self.triangles
        );
        if loose {
            self.loose_count += 1;
            ensure!(
                self.loose_count <= LAYER_MAX_LOOSE_CUSTOM,
                "At most {LAYER_MAX_LOOSE_CUSTOM} loose custom designs fit in one layer, including removed items."
            );
            self.loose_parts = self.loose_parts.saturating_add(m.parts);
            ensure!(
                self.loose_parts <= LAYER_MAX_LOOSE_PARTS,
                "Loose custom designs together exceed {LAYER_MAX_LOOSE_PARTS} parts across this layer, including removed items ({} parts). Simplify or clear a loose design first.",
                self.loose_parts
            );
            self.loose_triangles = self.loose_triangles.saturating_add(m.triangles);
            ensure!(
                self.loose_triangles <= LAYER_MAX_LOOSE_TRIANGLES,
                "Loose custom designs together exceed {LAYER_MAX_LOOSE_TRIANGLES} triangles across this layer, including removed items ({} triangles). Simplify or clear a loose design first.",
                self.loose_triangles
            );
        }
        Ok(())
    }
}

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
    // Exact craft cost cached once per novel validated design.
    #[serde(skip)]
    pub(crate) craft_metrics: CachedCraftMetrics,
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
            craft_metrics: CachedCraftMetrics::default(),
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub water: Option<crate::liquid::Wish>,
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
            water: None,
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
    Magnify {
        power: f32,
        who: Option<String>,
        point: Option<[f32; 3]>,
    },
    Grip {
        slot: usize,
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
    Sound {
        cue: crate::sound::SoundCue,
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

#[cfg(test)]
thread_local! {
    static LAZY_LOADS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

struct LazySpec<'a> {
    spec: &'a crate::transit::Spec,
    body_json: OnceCell<Vec<u8>>,
    joints_json: OnceCell<Vec<u8>>,
}

impl<'a> LazySpec<'a> {
    fn new(spec: &'a crate::transit::Spec) -> Self {
        Self {
            spec,
            body_json: OnceCell::new(),
            joints_json: OnceCell::new(),
        }
    }

    fn json_bytes(&self, kind: i32) -> Option<&[u8]> {
        let cell = if kind == 0 {
            &self.body_json
        } else {
            &self.joints_json
        };
        if let Some(bytes) = cell.get() {
            return Some(bytes);
        }
        #[cfg(test)]
        LAZY_LOADS.with(|c| c.set(c.get() + 1));
        let mut encoded = if kind == 0 {
            self.spec.body_json().ok()?
        } else {
            self.spec.joints_json().ok()?
        };
        encoded.push(0);
        let _ = cell.set(encoded);
        cell.get().map(Vec::as_slice)
    }
}

unsafe extern "C" fn load_lazy_motion(
    userdata: *const c_void,
    handle: u32,
    kind: i32,
    out_len: *mut usize,
) -> *const c_char {
    if userdata.is_null() || out_len.is_null() || (kind != 0 && kind != 1) {
        return std::ptr::null();
    }
    // SAFETY: Realm::eval / Realm::rehearse pass a live &Vec<LazySpec<'_>> for the
    // duration of the synchronous dream_eval call. OnceCell provides interior
    // mutability without moving the Vec backing allocation.
    let specs = unsafe { &*(userdata as *const Vec<LazySpec<'_>>) };
    let Some(entry) = specs.get(handle as usize) else {
        return std::ptr::null();
    };
    let Some(bytes) = entry.json_bytes(kind) else {
        return std::ptr::null();
    };
    unsafe {
        *out_len = bytes.len() - 1;
    }
    bytes.as_ptr() as *const c_char
}

#[derive(Deserialize)]
struct KeptSpec(u8, i32, usize, usize, u8, u8);

/// Source for a single snapshot. Every call to eval starts in a new
/// QuickJS realm, including surveys and rehearsals of a model's controls.
pub(crate) struct Realm<'a> {
    context: String,
    specs: Vec<LazySpec<'a>>,
}
impl<'a> Realm<'a> {
    pub(crate) fn new(
        old: &'a Mood,
        scene: Option<&crate::game::Game>,
        aim: Option<&crate::persona::Aim>,
    ) -> Result<Self> {
        let mut specs = Vec::new();
        let mut register = |list: &'a [crate::transit::Spec]| -> Vec<(usize, u8)> {
            list.iter()
                .map(|s| {
                    let id = specs.len();
                    specs.push(LazySpec::new(s));
                    (id, u8::from(s.has_joints()))
                })
                .collect()
        };
        let motion_meta = register(&old.environment.motion);
        let removed_meta: Vec<(usize, Vec<(usize, u8)>)> = old
            .removed
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.parked.is_empty())
            .map(|(i, p)| (i, register(&p.parked)))
            .collect();
        let props_meta: Vec<(usize, Vec<(usize, u8)>)> = old
            .props
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.parked.is_empty())
            .map(|(i, p)| (i, register(&p.parked)))
            .collect();
        let origin_env = old.origin.unwrap_or(&old.environment);
        let origin_meta = if old.origin.is_none() {
            motion_meta.clone()
        } else {
            register(&origin_env.motion)
        };

        // Parse large numeric fields as data, not thousands of JavaScript
        // literals. Existing moving geometry stays on the Rust side behind
        // lazy JS proxies unless a rule reads or mutates it.
        let init = js_data(crate::transit::with_stripped_geometry(|| {
            serde_json::to_string(old)
        })?)?;
        let origin = serde_json::to_string(&crate::transit::with_stripped_geometry(|| {
            serde_json::to_string(origin_env)
        })?)?;
        let dream = js_data(serde_json::to_string(
            &scene.map(|g| g.rule_context(old, aim)),
        )?)?;
        let lazy_specs = serde_json::to_string(&serde_json::json!({
            "m": motion_meta,
            "r": removed_meta,
            "p": props_meta,
        }))?;
        let origin_specs = serde_json::to_string(&origin_meta)?;
        Ok(Self {
            context: format!(
                "const INITIAL={init};const dream={dream};globalThis.__vowsOriginJson={origin};globalThis.__vowsLazySpecs={lazy_specs};globalThis.__vowsOriginSpecs={origin_specs};\n"
            ),
            specs,
        })
    }

    fn loader(&self) -> (Option<native::MotionLoaderFn>, *const c_void) {
        if self.specs.is_empty() {
            (None, std::ptr::null())
        } else {
            (
                Some(load_lazy_motion),
                (&self.specs as *const Vec<LazySpec<'a>>).cast::<c_void>(),
            )
        }
    }

    pub(crate) fn eval(&self, lots: &str, sites: &str, code: &str) -> Result<Vec<u8>> {
        let (loader, ctx) = self.loader();
        native::evaluate_scene(
            format!(
                "{}const lotSurvey={lots};\nconst siteSurvey={sites};",
                self.context
            ),
            code,
            loader,
            ctx,
        )
    }

    pub(crate) fn rehearse(&self, code: &str) -> Result<Vec<u8>> {
        let (loader, ctx) = self.loader();
        native::evaluate_rehearse(
            format!(
                "{}const lotSurvey=null;\nconst siteSurvey=null;",
                self.context
            ),
            code,
            loader,
            ctx,
        )
    }

    fn restore_kept(&self, w: &mut Mood, kept: &[KeptSpec]) -> Result<()> {
        if kept.is_empty() {
            return Ok(());
        }
        ensure!(
            w.environment.motion.len() <= 8 && w.removed.iter().all(|p| p.parked.len() <= 8),
            "Keep at most 8 motions and 24 moving copies in this layer."
        );
        ensure!(w.removed.len() <= 60, "Too many simultaneous changes");
        let mut seen = HashSet::with_capacity(kept.len());
        let mut handle_uses = vec![0_usize; self.specs.len()];
        let mut reused_bytes = 0_usize;
        for &KeptSpec(kind, rem_idx, spec_idx, handle, keep_body, keep_joints) in kept {
            ensure!(
                keep_body <= 1 && keep_joints <= 1 && (keep_body | keep_joints) != 0,
                "Invalid motion reference"
            );
            ensure!(
                seen.insert((kind, rem_idx, spec_idx)),
                "Duplicate motion reference"
            );
            let entry = self.specs.get(handle).context("Invalid motion handle")?;
            let src = entry.spec;
            ensure!(
                keep_joints == 0 || src.has_joints(),
                "Invalid motion joints reference"
            );
            handle_uses[handle] += 1;
            if handle_uses[handle] > 1 {
                if keep_body == 1 {
                    reused_bytes += entry.json_bytes(0).map_or(0, |b| b.len().saturating_sub(1));
                }
                if keep_joints == 1 {
                    reused_bytes += entry.json_bytes(1).map_or(0, |b| b.len().saturating_sub(1));
                }
                // Guard against aliasing a heavy spec dozens of times across
                // removed props before transit::validate checks MOTION_BYTES.
                ensure!(
                    reused_bytes <= crate::transit::MOTION_BYTES * 2,
                    "Active and removed moving designs together exceed 384 KiB. Simplify the geometry."
                );
            }
            let dst = match kind {
                0 => {
                    ensure!(rem_idx == -1, "Invalid motion target");
                    w.environment
                        .motion
                        .get_mut(spec_idx)
                        .context("Invalid motion index")?
                }
                1 => {
                    let r = usize::try_from(rem_idx)
                        .ok()
                        .context("Invalid parked prop index")?;
                    w.removed
                        .get_mut(r)
                        .context("Invalid parked prop index")?
                        .parked
                        .get_mut(spec_idx)
                        .context("Invalid parked motion index")?
                }
                _ => anyhow::bail!("Invalid motion target"),
            };
            if keep_body == 1 {
                dst.copy_body_from(src);
            }
            if keep_joints == 1 {
                dst.copy_joints_from(src);
            }
        }
        Ok(())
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
        let evaluate =
            |lots: &str, sites: &str| realm.eval(lots, sites, &format!("(()=>{{{code}\n}})()"));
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
        #[serde(deny_unknown_fields)]
        struct Evaluated {
            change: Change,
            origins: Vec<(Option<usize>, bool)>,
            #[serde(rename = "castSnow")]
            cast_snow: bool,
            plots: Vec<crate::interaction::Plot>,
            #[serde(default, rename = "keptMotion")]
            kept_motion: Vec<KeptSpec>,
        }
        let decode = |b: &[u8]| -> Result<Evaluated> {
            let mut evaluated = serde_json::from_slice::<Evaluated>(b)
                .map_err(|e| anyhow::anyhow!("Invalid world rule: {e}"))?;
            realm.restore_kept(&mut evaluated.change.w, &evaluated.kept_motion)?;
            Ok(evaluated)
        };
        let mut result = decode(&bytes)?;
        let mut seats = Vec::new();
        let mut surveyed_metrics = Vec::new();
        let slots: Vec<_> = result.plots.iter().map(|b| b.slot).collect();
        if !result.plots.is_empty() {
            // Run the same rule with resolved pivots. The first pass is a
            // survey only. Never commit its edits, timers or event handlers.
            let game = scene.context("buildHere needs a live room.")?;
            let (coords, metrics) = game.find_builds(
                aim,
                &result.change.w,
                &result.plots,
                &result.origins,
                preparing,
            )?;
            let points: Vec<_> = coords.iter().map(|site| site.at.to_array()).collect();
            let sites = js_data(serde_json::to_string(&points)?)?;
            let mut next = decode(&evaluate(&lot_data, &sites)?)?;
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
            // Only carry over surveyed metrics for props whose design stayed
            // identical on replay, and canonicalize the Design to prevent -0.0
            // byte inflation between survey and commit.
            for (slot, m) in metrics {
                if let (Some(before), Some(after)) = (
                    result.change.w.props.get(slot),
                    next.change.w.props.get_mut(slot),
                ) && after.asset == before.asset
                    && after.design == before.design
                {
                    after.design = before.design.clone();
                    surveyed_metrics.push((slot, m));
                }
            }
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
            kept_motion: _,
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
                if original.design == p.design {
                    // Canonicalize equal floats so -0.0 mutations cannot inflate
                    // serialized bytes past budget limits or miss CraftCache.
                    p.design = original.design.clone();
                    p.craft_metrics = original.craft_metrics;
                }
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
        // Both Fitted and Pending placements have already meshed every surveyed
        // recipe in find_builds and verified exact design equality on replay.
        let checked = if matches!(v.placement, Placement::Fitted | Placement::Pending(_)) {
            surveyed_metrics.as_slice()
        } else {
            &[]
        };
        Ok((
            v.validate_after_survey(old, preparing || frost, checked, false)?,
            frost,
        ))
    }

    #[cfg(test)]
    pub(crate) fn validated(self, old: &Mood, preparing: bool) -> Result<Self> {
        self.validate_after_survey(old, preparing, &[], false)
    }

    /// Revalidate a history undo/redo snapshot whose `Prop::craft_metrics`
    /// were populated by prior native validation and never mutated since.
    pub(crate) fn validated_replay(self, old: &Mood) -> Result<Self> {
        self.validate_after_survey(old, false, &[], true)
    }

    fn validate_after_survey(
        self,
        old: &Mood,
        preparing: bool,
        checked: &[(usize, dream_scenery::design::CraftMetrics)],
        trusted_cache: bool,
    ) -> Result<Self> {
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
            w.water.as_ref().is_none_or(crate::liquid::Wish::known),
            "Water can only remember a guest"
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
        LayerDesignBudget::precheck_mood(w)?;
        let active_len = v.w.props.len();
        let mut budget = LayerDesignBudget::default();
        let mut novel_slots = Vec::new();
        let mut loose_checks = Vec::new();
        // Pass 1: validate cheap prop fields, reuse already-validated metrics
        // (surveyed, inherited from old, or trusted history replay), and reject
        // over-budget layers before meshing any novel design.
        for (slot, p) in v.w.props.iter_mut().chain(&mut v.w.removed).enumerate() {
            ensure!(inside(p.x, p.z), "Place objects inside the scene");
            p.finish
                .validate_prop(&p.asset)
                .map_err(anyhow::Error::msg)?;
            match (&*p.asset, p.design.is_some()) {
                ("custom", true) => {
                    let original = old.props.iter().chain(&old.removed).find(|before| {
                        Arc::ptr_eq(&p.instance, &before.instance)
                            && before.asset == p.asset
                            && before.design == p.design
                    });
                    if let Some(before) = original {
                        p.design = before.design.clone();
                    }
                    let trusted_prop = trusted_cache && p.craft_metrics.get().is_some();
                    let cached = checked
                        .iter()
                        .find_map(|&(s, m)| (s == slot).then_some(m))
                        .or_else(|| original.and_then(|b| b.craft_metrics.get()))
                        .or_else(|| trusted_cache.then(|| p.craft_metrics.get()).flatten());
                    if let Some(m) = cached {
                        p.craft_metrics.set(m);
                        budget.add(m, p.loose.is_some())?;
                    } else {
                        novel_slots.push(slot);
                    }
                    if p.loose.is_some()
                        && !trusted_prop
                        && !original.is_some_and(|before| {
                            p.same_body(before) && before.parked.is_empty() == p.parked.is_empty()
                        })
                    {
                        loose_checks.push(slot);
                    }
                }
                (asset, false) if ASSETS.contains(&asset) => {
                    ensure!(
                        p.loose.is_none(),
                        "Use loose() only on a craft() or buildHere() prop."
                    );
                }
                _ => anyhow::bail!("Use create for a catalog item or craft for a new design"),
            }
        }
        // Early exit if already-cached designs leave no unit capacity for novel ones.
        if !novel_slots.is_empty() {
            ensure!(
                budget.units + novel_slots.len() * SMALL_DESIGN_UNITS <= LAYER_DESIGN_BUDGET_UNITS,
                "Custom designs exceed this layer's complexity budget ({}/{} units already used, including removed items). Simplify or clear an old design first.",
                budget.units,
                LAYER_DESIGN_BUDGET_UNITS
            );
        }
        // Pass 2: validate and cache each novel design once, checking aggregate
        // bytes, parts, copies, actual triangles, heavy count, and cost units.
        for slot in novel_slots {
            let (p, list, index) = if slot < active_len {
                (&mut v.w.props[slot], "props", slot)
            } else {
                (
                    &mut v.w.removed[slot - active_len],
                    "removed",
                    slot - active_len,
                )
            };
            let spec = p.design.as_ref().expect("custom design");
            let metrics = spec
                .validate_craft_metrics()
                .map_err(|reason| anyhow::anyhow!("w.{list}[{index}].design — {reason}"))?;
            p.craft_metrics.set(metrics);
            budget.add(metrics, p.loose.is_some())?;
        }
        // Pass 3: validate novel/changed loose hulls only after layer budgets pass.
        for slot in loose_checks {
            let p = if slot < active_len {
                &v.w.props[slot]
            } else {
                &v.w.removed[slot - active_len]
            };
            crate::dynamics::loose::validate_custom_loose(p)?;
        }
        let w = &v.w;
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
        crate::sound::validate_edits(&v.edits)?;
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
                    Edit::Magnify {
                        power,
                        ref who,
                        point,
                    } =>
                        (1.0..=8.).contains(&power)
                            && who
                                .as_ref()
                                .is_none_or(|name| (1..=64).contains(&name.trim().len()))
                            && point.is_none_or(|p| p.iter().all(|v| v.abs() <= 200.))
                            && (who.is_none() || point.is_none())
                            && (power > 1. || (who.is_none() && point.is_none())),
                    Edit::Grip { slot } => w
                        .props
                        .get(slot)
                        .is_some_and(|p| p.loose.is_some() && p.design.is_some()),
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
                    Edit::Sound { ref cue } => {
                        cue.check(w.props.len())?;
                        true
                    }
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
                // The JS mount and sound prop indices refer to the submitted ordering.
                for m in &mut v.w.environment.motion {
                    m.remap_mount(&slots);
                }
                for e in &mut v.edits {
                    if let Edit::Sound { cue } = e
                        && let Some(slot) = &mut cue.slot
                    {
                        // SoundCue::check validated this index before canonicalization.
                        *slot = slots[*slot];
                    }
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
        let mut hands = v.edits.iter_mut().filter(|e| {
            matches!(
                e,
                Edit::Equip { .. } | Edit::Wield { .. } | Edit::Grip { .. }
            )
        });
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
mod motion_tests;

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
        for program in BOOK.programs.values() {
            assert_eq!(program.seconds, 720);
            let mut end = 0.;
            for cue in &program.cues {
                assert!(cue.call_at() > end);
                end = cue.at + cue.event().seconds;
            }
            assert!(end < program.seconds as f32);
        }
        for seed in 0..100 {
            let d = Dream::new(seed);
            let w = d.fill(&d.mission().witness);
            assert!(!w.contains(NAMES[d.answer]), "witness leaks answer: {w}");
            assert!(
                w.contains("garage") || w.contains("strongbox"),
                "witness should point to dream-gated lead: {w}"
            );
        }
    }

    #[test]
    fn custom_design_cost_policy_preserves_old_heavy_four_and_bounds_mixed_layers() {
        let w = Mood::new(&Dream::new(42));
        // Heavy by part count (> 12 parts).
        let heavy_parts =
            "Array.from({length:13},(_,k)=>box('wood',[0,0.05+k*0.08,0],[0.2,0.1,0.2],0))";
        // Heavy by actual triangles (> 8,000 tris from a SINGLE fluted turn part!).
        let heavy_tris = "[{at:[0,0,0],finish:'opal',form:{kind:'turn',profile:Array.from({length:26},(_,k)=>[k===0||k===25?0:0.18,k*0.04]),flutes:[24,180,0.02]}}]";
        // Heavy by repeated copies (> 32 copies from 1 part).
        let heavy_copies = "[radial(36,0.2,box('brass',[0,0.1,0],[0.04,0.2,0.04],0))]";
        // Small compact piece (1 beveled box).
        let small = "[box('porcelain',[0,0.045,0],[0.014,0.09,0.045],0.002)]";

        // 1. Preserves old cap: 4 heavy designs (mixed heavy causes) succeed.
        let four_heavy = format!(
            "craft('H1',-3,0,{heavy_parts});\
             craft('H2',-1,0,{heavy_tris});\
             craft('H3',1,0,{heavy_copies});\
             craft('H4',3,0,{heavy_tris});"
        );
        let c4 = Change::parse(&w, &four_heavy).unwrap();
        let custom4: Vec<_> = c4.w.props.iter().filter(|p| p.design.is_some()).collect();
        assert_eq!(custom4.len(), 4);
        assert!(custom4.iter().all(|p| p.craft_metrics.get().is_some()));
        // Verify the single-part fluted turn actually measured > 8,000 triangles.
        let h2_tris = custom4[1].craft_metrics.get().unwrap().triangles;
        assert!(
            h2_tris > SMALL_MAX_TRIANGLES,
            "expected > 8k tris, got {h2_tris}"
        );

        // 2. Never more than 4 heavy assets — even 5 single-part fluted turns fail!
        let five_heavy_tris = format!("for(let i=0;i<5;i++) craft('Fluted'+i,i-2,0,{heavy_tris});");
        let err = Change::parse(&w, &five_heavy_tris).unwrap_err().to_string();
        assert!(err.contains("heavy"), "{err}");

        // 3. 4 heavy + 1 tiny small piece fails (25 > 24 budget units).
        let err = Change::parse(&w, &format!("{four_heavy} craft('Tiny',5,0,{small});"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("budget") || err.contains("heavy"), "{err}");

        // 4. 3 heavy + 6 small = 24 units succeeds; 3 heavy + 7 small = 25 units fails.
        let three_heavy = format!(
            "craft('H1',-3,0,{heavy_parts});craft('H2',-1,0,{heavy_tris});craft('H3',1,0,{heavy_copies});"
        );
        assert!(
            Change::parse(
                &w,
                &format!("{three_heavy} for(let i=0;i<6;i++) craft('S'+i,i*0.3,2,{small});")
            )
            .is_ok()
        );
        assert!(
            Change::parse(
                &w,
                &format!("{three_heavy} for(let i=0;i<7;i++) craft('S'+i,i*0.3,2,{small});")
            )
            .is_err()
        );

        // 5. 2 heavy + 10 small = 22 units, 12 designs succeeds; 13th small fails.
        let two_heavy_ten_small = format!(
            "craft('H1',-3,0,{heavy_parts});craft('H2',3,0,{heavy_tris});\
             for(let i=0;i<10;i++) craft('S'+i,(i-5)*0.2,2,{small});"
        );
        assert!(Change::parse(&w, &two_heavy_ten_small).is_ok());
        assert!(
            Change::parse(
                &w,
                &format!("{two_heavy_ten_small} craft('S10',4,2,{small});")
            )
            .is_err()
        );

        // 6. 12 small designs succeed; 13 small designs fail (including via w.removed!).
        let twelve_small = format!("for(let i=0;i<12;i++) craft('S'+i,(i-6)*0.2,2,{small});");
        let c12 = Change::parse(&w, &twelve_small).unwrap();
        assert!(
            Change::parse(
                &c12.w,
                &format!("removeProp('S0',0,0); craft('S12',4,2,{small});")
            )
            .is_err(),
            "removed custom designs must still count toward layer budget"
        );
        // Removing all custom props and clearing removed frees the budget.
        assert!(
            Change::parse(
                &c12.w,
                &format!("removeProp('S0',0,0); w.removed=[]; craft('S12',4,2,{small});")
            )
            .is_ok()
        );

        // 7. Aggregate part budget (192) blocks 2×48-part heavy + 10×10-part small (196 > 192).
        let parts48 =
            "Array.from({length:48},(_,k)=>box('wood',[0,0.02+k*0.03,0],[0.2,0.04,0.2],0))";
        let parts10 =
            "Array.from({length:10},(_,k)=>box('wood',[0,0.02+k*0.03,0],[0.1,0.04,0.1],0))";
        let err = Change::parse(
            &w,
            &format!(
                "craft('Big1',-3,0,{parts48});craft('Big2',3,0,{parts48});\
                 for(let i=0;i<10;i++) craft('P'+i,(i-5)*0.3,2,{parts10});"
            ),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("192 parts"), "{err}");

        // 8. Aggregate loose budgets preserve 4×24 loose parts / 32k loose tris
        //    while blocking 10×10 loose parts (100 > 96) and 10×~4,600 loose tris (> 32,000).
        let loose_parts24 =
            "Array.from({length:24},(_,k)=>box('wood',[0,0.015+k*0.02,0],[0.12,0.03,0.12],0))";
        assert!(
            Change::parse(
                &w,
                &format!("for(let i=0;i<4;i++) loose(craft('L'+i,i-1.5,2,{loose_parts24}));")
            )
            .is_ok()
        );
        let err = Change::parse(
            &w,
            &format!("for(let i=0;i<10;i++) loose(craft('L'+i,(i-5)*0.3,2,{parts10}));"),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("96 parts"), "{err}");

        // Each small loose fluted drum (16*8*16*2 = 4,096 tris <= 8,000) is valid singly,
        // so 4 succeed (~16.4k <= 32k) while 8 fail (~32.8k > 32k).
        let dense_loose = "[{at:[0,0,0],finish:'porcelain',form:{kind:'turn',profile:Array.from({length:17},(_,k)=>[k===0||k===16?0:0.12,k*0.02]),flutes:[16,90,0.01]}}]";
        let c_dl4 = Change::parse(
            &w,
            &format!("for(let i=0;i<4;i++) loose(craft('DL'+i,i-1.5,2,{dense_loose}));"),
        )
        .unwrap();
        let dl_tris = c_dl4
            .w
            .props
            .last()
            .unwrap()
            .craft_metrics
            .get()
            .unwrap()
            .triangles;
        assert!(
            (4_000..=SMALL_MAX_TRIANGLES).contains(&dl_tris),
            "got {dl_tris}"
        );
        let err = Change::parse(
            &w,
            &format!("for(let i=0;i<8;i++) loose(craft('DL'+i,(i-4)*0.4,2,{dense_loose}));"),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("32000 triangles"), "{err}");

        // 9. Unit-level boundary verification for aggregate bytes (96 KiB),
        //    copies (768), and total triangles (420,000).
        use dream_scenery::design::CraftMetrics;
        let max_heavy = CraftMetrics {
            bytes: dream_scenery::design::MAX_BYTES,
            parts: dream_scenery::design::MAX_PARTS,
            copies: dream_scenery::design::MAX_COPIES,
            triangles: dream_scenery::design::MAX_TRIANGLES,
        };
        let mut b4 = LayerDesignBudget::default();
        for _ in 0..4 {
            b4.add(max_heavy, false).unwrap();
        }
        assert_eq!(b4.bytes, LAYER_MAX_DESIGN_BYTES);
        assert_eq!(b4.parts, LAYER_MAX_DESIGN_PARTS);
        assert_eq!(b4.copies, LAYER_MAX_DESIGN_COPIES);
        assert_eq!(b4.triangles, LAYER_MAX_DESIGN_TRIANGLES);
        // Any 5th item on top of 4 max heavy fails.
        assert!(
            b4.add(
                CraftMetrics {
                    bytes: 100,
                    parts: 1,
                    copies: 1,
                    triangles: 12,
                },
                false
            )
            .is_err()
        );
        // Explicit aggregate byte ceiling check (3×24 KiB + 6×4 KiB = 96 KiB exact ok).
        let mut b_bytes = LayerDesignBudget::default();
        for _ in 0..3 {
            b_bytes
                .add(
                    CraftMetrics {
                        bytes: 24 * 1024,
                        parts: 10,
                        copies: 10,
                        triangles: 1000,
                    },
                    false,
                )
                .unwrap();
        }
        for _ in 0..6 {
            b_bytes
                .add(
                    CraftMetrics {
                        bytes: 4 * 1024,
                        parts: 1,
                        copies: 1,
                        triangles: 100,
                    },
                    false,
                )
                .unwrap();
        }
        assert_eq!(b_bytes.bytes, LAYER_MAX_DESIGN_BYTES);
        assert_eq!(b_bytes.units, LAYER_DESIGN_BUDGET_UNITS);
    }

    #[test]
    fn cached_craft_metrics_survive_unrelated_edits_and_never_bypass_untrusted_mutation() {
        let w = Mood::new(&Dream::new(42));
        let c1 = Change::parse(
            &w,
            "craft('Piece',0,2,[box('wood',[0,0.1,0],[0.2,0.2,0.2],0)])",
        )
        .unwrap();
        let m1 = c1.w.props.last().unwrap().craft_metrics.get().unwrap();
        assert_eq!(m1.parts, 1);
        assert_eq!(m1.triangles, 12);

        // Unrelated edit inherits cached metrics without altering Mood equality.
        let c2 = Change::parse(&c1.w, "w.dark=true").unwrap();
        assert_eq!(c2.w.props.last().unwrap().craft_metrics.get(), Some(m1));
        assert_eq!(c2.w.props, c1.w.props);

        // Mutating 0 to -0 (both via JS and via direct Rust f32 bit flip)
        // canonicalizes the design back to original so serialized bytes cannot
        // inflate past cached craft_metrics.bytes.
        let c_neg0 = Change::parse(
            &c1.w,
            "w.dark=true; const p=nearestProp('Piece',0,2); p.design.parts[0].at=[-0,0.1,-0]; p.design.parts[0].angles=[-0,-0,-0];",
        )
        .unwrap();
        let p_neg0 = c_neg0.w.props.last().unwrap();
        let serialized_len = serde_json::to_vec(p_neg0.design.as_ref().unwrap())
            .unwrap()
            .len();
        assert_eq!(serialized_len, m1.bytes);
        assert_eq!(p_neg0.craft_metrics.get(), Some(m1));
        assert!(p_neg0.design.as_ref().unwrap().parts[0].at[0].is_sign_positive());

        let mut rust_neg0 = c1.w.clone();
        rust_neg0.dark = true;
        rust_neg0
            .props
            .last_mut()
            .unwrap()
            .design
            .as_mut()
            .unwrap()
            .parts[0]
            .at[0] = -0.0;
        let rust_neg0_raw_bytes =
            serde_json::to_vec(rust_neg0.props.last().unwrap().design.as_ref().unwrap())
                .unwrap()
                .len();
        assert_eq!(rust_neg0_raw_bytes, m1.bytes + 1);
        let checked_neg0 = Change {
            placement: Default::default(),
            w: rust_neg0,
            edits: vec![],
            moves: vec![],
            direction: None,
            train: None,
            picture: None,
            lamp: None,
            deferred: None,
        }
        .validated(&c1.w, false)
        .unwrap();
        let p_rust_neg0 = checked_neg0.w.props.last().unwrap();
        assert!(p_rust_neg0.design.as_ref().unwrap().parts[0].at[0].is_sign_positive());
        assert_eq!(
            serde_json::to_vec(p_rust_neg0.design.as_ref().unwrap())
                .unwrap()
                .len(),
            m1.bytes
        );

        // Untrusted mutation of a Prop that still holds stale craft_metrics
        // must NOT bypass validation under Change::validated().
        let mut tampered = c1.w.clone();
        tampered
            .props
            .last_mut()
            .unwrap()
            .design
            .as_mut()
            .unwrap()
            .parts[0]
            .at[1] = -0.5;
        let bad = Change {
            placement: Default::default(),
            w: tampered,
            edits: vec![],
            moves: vec![],
            direction: None,
            train: None,
            picture: None,
            lamp: None,
            deferred: None,
        };
        assert!(bad.validated(&c1.w, false).is_err());
    }
}
