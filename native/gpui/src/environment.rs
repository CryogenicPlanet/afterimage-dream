//! The shared generator knows about footprints. A mission supplies just
//! enough data to give each visit a different view from its windows.
use anyhow::{Context, ensure};
use dream_scenery::vista::{self, ExteriorAnchor, Landscape, Site, Sky, Vista};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, rc::Rc};
use std::{
    collections::BTreeMap,
    io::Write,
    path::Path,
    sync::{LazyLock, OnceLock},
};
type Profiles = BTreeMap<String, Environment>;
static OVERRIDES: OnceLock<Profiles> = OnceLock::new();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Downpour {
    #[default]
    Snow,
    Rain,
    Petals,
    Embers,
    Stars,
    Ash,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shower {
    pub kind: Downpour,
    pub color: Option<u32>,
    pub wind: [f32; 2],
    pub density: f32,
    pub speed: f32,
    pub scale: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lightning: f32,
}
fn is_zero(v: &f32) -> bool {
    *v == 0.
}
impl Default for Shower {
    fn default() -> Self {
        Self {
            kind: Downpour::Snow,
            color: None,
            wind: [0.; 2],
            density: 1.,
            speed: 1.,
            scale: 1.,
            lightning: 0.,
        }
    }
}
impl Shower {
    fn validate(&self) -> Result<(), &'static str> {
        if self.color.is_some_and(|c| c > 0xffffff)
            || !self.wind.iter().all(|v| v.abs() <= 20.)
            || !(0. ..=2.).contains(&self.density)
            || self.speed.abs() > 3.
            || !self.speed.is_finite()
            || !(0.2..=5.).contains(&self.scale)
            || !(0. ..=2.).contains(&self.lightning)
        {
            return Err(
                "Use a six-digit RGB tint, wind [x,z] within ±20 m/s, density 0–2, speed -3–3, size scale 0.2–5, lightning 0–2.",
            );
        }
        Ok(())
    }
    pub fn snow(&self) -> f32 {
        if self.kind == Downpour::Snow {
            self.density.min(1.)
        } else {
            0.
        }
    }
    pub fn rain(&self) -> f32 {
        if self.kind == Downpour::Rain {
            self.density.min(1.)
        } else {
            0.
        }
    }
    pub fn shelter(&self) -> bool {
        self.density >= 0.7
            && matches!(
                self.kind,
                Downpour::Rain | Downpour::Snow | Downpour::Ash | Downpour::Embers
            )
    }
    fn appearance(&self) -> &'static str {
        if self.density == 0. {
            return "the air clears";
        }
        if self.speed == 0. {
            return "the air hangs perfectly still";
        }
        match (self.kind, self.speed < 0.) {
            (Downpour::Snow, false) => "snow falls",
            (Downpour::Snow, true) => "snow rises into the sky",
            (Downpour::Rain, false) if self.lightning > 0. => "a storm breaks overhead",
            (Downpour::Rain, false) => "rain sweeps across the ground",
            (Downpour::Rain, true) => "rain streaks back up into the sky",
            (Downpour::Petals, false) => "petals flutter down",
            (Downpour::Petals, true) => "petals spiral into the air",
            (Downpour::Embers, false) => "embers rise",
            (Downpour::Embers, true) => "embers rain down",
            (Downpour::Stars, false) => "stars fall like sparks",
            (Downpour::Stars, true) => "starlight streams upward",
            (Downpour::Ash, false) => "ash falls",
            (Downpour::Ash, true) => "ash lifts into the sky",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Environment {
    pub lens: Lens,
    pub landscape: Landscape,
    pub sky: Sky,
    pub fold: Option<vista::Fold>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub motion: Vec<crate::transit::Spec>,
    pub stairs: Option<crate::paradox::Staircase>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub portals: Vec<crate::portal::Pair>,
    pub mezzanine: bool,
    pub mobius: Option<crate::mobius::Mobius>,
    pub lift: Option<crate::hyperhotel::HyperHotel>,
    pub strata: Option<crate::strata::Strata>,
    pub cascade: Option<crate::waterloop::WaterLoop>,
    /// None inherits the visit's seeded weather. An explicit zero is clear.
    pub shower: Option<Shower>,
}
/// Stable discriminants shared with dream_print in film.wgsl. A style is
/// part of the editable scene, independent of device quality and UI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum ArtStyle {
    #[default]
    Natural = 0,
    Afterglow = 1,
    StainedGlass = 2,
    Cyanotype = 3,
    Ink = 4,
    Gouache = 5,
    Noir = 6,
    Gilded = 7,
    Neon = 8,
    Sodium = 9,
}

/// Print response belongs to the current dream. UI and accessibility text
/// are drawn afterwards, even on a portal, recollection or shutter exposure.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Lens {
    pub style: ArtStyle,
    /// How strongly the glass splits colours, and at 0 there is no light show
    /// either. The dream multiplies it, see `dispersion` in render/mod.rs.
    pub prism: f32,
    pub stars: f32,
    pub bloom: f32,
    pub contrast: f32,
    pub grain: f32,
    /// Anamorphic cinema glass, see render/anamorphic.wgsl. None leaves the choice to
    /// the player's graphics settings, and 0 takes it off in this dream.
    pub anamorphic: Option<f32>,
}
impl Default for Lens {
    fn default() -> Self {
        Self {
            style: ArtStyle::Natural,
            prism: 1.,
            stars: 1.,
            bloom: 1.,
            contrast: 1.,
            grain: 1.,
            anamorphic: None,
        }
    }
}
impl Lens {
    /// How much anamorphic glass the view has, given what the player has chosen.
    pub fn glass(&self, chosen: bool) -> f32 {
        self.anamorphic.unwrap_or(f32::from(u8::from(chosen)))
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        if ![
            self.prism,
            self.stars,
            self.bloom,
            self.grain,
            self.contrast,
            self.anamorphic.unwrap_or(0.),
        ]
        .iter()
        .all(|v| (0. ..=3.).contains(v))
        {
            return Err("Use lens strengths from 0 to 3.");
        }
        Ok(())
    }
}

// Validation, pointing and mesh upload share generated landscapes across
// the active dream stack (hotel plus up to three nested layers).
struct Survey {
    seed: u32,
    site: Site,
    recipe: Landscape,
    view: Rc<Vista>,
}
const MAX_SURVEYS: usize = 4;
thread_local! {
    static CURRENT: RefCell<std::collections::VecDeque<Survey>> =
        const { RefCell::new(std::collections::VecDeque::new()) };
}
pub fn survey(seed: u32, site: Site, recipe: &Landscape) -> Result<Rc<Vista>, &'static str> {
    CURRENT.with_borrow_mut(|cache| {
        if let Some(pos) = cache
            .iter()
            .rposition(|c| c.seed == seed && c.site == site && c.recipe == *recipe)
        {
            if pos + 1 < cache.len()
                && let Some(entry) = cache.remove(pos)
            {
                cache.push_back(entry);
            }
            return Ok(cache.back().unwrap().view.clone());
        }
        let view = Rc::new(vista::generate(seed, site, recipe)?);
        if cache.len() >= MAX_SURVEYS {
            cache.pop_front();
        }
        cache.push_back(Survey {
            seed,
            site,
            recipe: recipe.clone(),
            view: view.clone(),
        });
        Ok(view)
    })
}

impl crate::game::Game {
    pub(crate) fn exterior_view(&self) -> Option<Rc<Vista>> {
        if let Some(trip) = &self.excursion {
            return Some(trip.surface.clone());
        }
        survey(
            self.hotel.seed,
            self.hotel.footprint_site(),
            &self.mood.environment.landscape,
        )
        .ok()
    }

    /// One intrinsic chord of Aim::trace. A room wall, moving prop or vehicle
    /// can hide a hillside even if the landscape itself has an unobstructed ray.
    pub(crate) fn exterior_hit(
        &self,
        eye: Vec3,
        unit: Vec3,
        limit: f32,
    ) -> Option<(f32, Vec3, ExteriorAnchor)> {
        let hit = self.exterior_view()?.exterior_hit(
            eye,
            unit,
            self.time(),
            self.weather_clock,
            limit,
        )?;
        let end = eye + unit * hit.0;
        (self.nav.line(eye, end)
            && self.world.clear_ray(eye, end)
            && self.fleet.clear_ray(eye, end, None))
        .then_some(hit)
    }

    pub(crate) fn exterior_at(&self, anchor: &ExteriorAnchor) -> Option<(Vec3, Vec3)> {
        self.exterior_view()?
            .exterior_at(anchor, self.time(), self.weather_clock)
    }
}

#[test]
fn exterior_cast_stops_at_closed_solids_and_leaves_detached_floors_alone() {
    use crate::{game::Game, navigation::Solid};
    use glam::{Vec3, vec3};
    let mut game = Game::new(613998).unwrap();
    game.start();
    game.rule(
        "landscape({relief:0,town:0,river:0,forest:0,rocks:0,water:-10});roam(0,-50)",
        0,
    )
    .unwrap();
    let eye = vec3(0., 30., -50.);
    let hit = |g: &Game| g.exterior_hit(eye, -Vec3::Y, 120.);
    let (d, _, anchor) = hit(&game).unwrap();
    let contact = game.exterior_at(&anchor).unwrap().0;
    assert!(contact.distance(eye - Vec3::Y * d) < 0.0001);
    game.nav
        .solids
        .push(Solid::new(eye - Vec3::Y * 3., Vec3::ONE));
    assert!(hit(&game).is_none());
    game.nav.solids.pop();
    game.rule("sculpt(0,-50,10,3)", 0).unwrap();
    assert!(game.exterior_at(&anchor).unwrap().0.y > contact.y + 2.8);
    game.rule("stairs()", 0).unwrap();
    assert!(game.excursion.as_ref().unwrap().detached());
    // The detached eye must miss even if aimed at the physical ground.
    let camera = &mut game.excursion.as_mut().unwrap().camera;
    camera.p = glam::vec2(0., -50.);
    camera.eye = 30.;
    camera.pitch = -std::f32::consts::FRAC_PI_2;
    assert!(matches!(
        game.sightline(120.).contact,
        crate::contact::Hit::Air
    ));
    assert!(hit(&game).is_some() && game.exterior_at(&anchor).is_some());
}

#[test]
fn exterior_cast_uses_the_intrinsic_chords_of_a_folded_balcony_view() {
    use crate::{data::xz, game::Game, persona::Aim};
    let mut g = Game::new(613998).unwrap();
    g.start();
    g.rule("fold({seconds:0});landscape({town:0,forest:0,rocks:0,relief:0,river:0});landmark('signal',0,-87,2,[oval('gold',[0,1,0],[1,1,1])])",0).unwrap();
    let map = g.exterior_view().unwrap();
    let center = map.assemblies[0].anchors[0]
        .transform
        .transform_point3(Vec3::Y);
    g.camera.p = glam::vec2(0., -16.);
    g.camera.eye = 2.35;
    let d = (g.bend().point(center) - xz(g.camera.p, g.camera.eye)).normalize();
    g.camera.yaw = (-d.x).atan2(-d.z);
    g.camera.pitch = d.y.asin();
    let (p, anchor) = Aim::trace(&g, g.camera, 151., |eye, unit, limit| {
        let (t, _, a) = g.exterior_hit(eye, unit, limit)?;
        Some((eye + unit * t, a))
    })
    .unwrap();
    assert!(p.distance(center) < 2.1);
    assert!(g.exterior_at(&anchor).unwrap().0.distance(p) < 0.001);
    g.rule("eraseLandmark('signal')", 0).unwrap();
    assert!(g.exterior_at(&anchor).is_none());
}

// The recipe stores one mesh for many copies. Diff by name, then by
// placement, so moving or deleting an echo never reports a new skyline.
struct LandmarkChange<'a> {
    name: &'a str,
    before: &'a [vista::Placement],
    after: &'a [vista::Placement],
    reshaped: bool,
}
fn landmark_changes<'a>(
    a: &'a Landscape,
    b: &'a Landscape,
) -> impl Iterator<Item = LandmarkChange<'a>> {
    let mut names = BTreeMap::new();
    for item in &a.landmarks {
        names.insert(item.design.name.as_str(), (Some(item), None));
    }
    for item in &b.landmarks {
        names.entry(item.design.name.as_str()).or_default().1 = Some(item);
    }
    names
        .into_iter()
        .filter(|(_, (old, new))| old != new)
        .map(|(name, (old, new))| LandmarkChange {
            name,
            before: old.map_or(&[], |l| l.placements.as_slice()),
            after: new.map_or(&[], |l| l.placements.as_slice()),
            reshaped: old.zip(new).is_some_and(|(a, b)| a.design != b.design),
        })
}
impl LandmarkChange<'_> {
    fn first(&self) -> (usize, &vista::Placement) {
        let (a, b) = if self.before.len() > self.after.len() {
            (self.after, self.before)
        } else {
            (self.before, self.after)
        };
        // Each named landmark has at least one copy. A deletion uses
        // the position before removal, including a trailing copy.
        let i = b
            .iter()
            .enumerate()
            .position(|(i, p)| a.get(i) != Some(p))
            .unwrap_or(0);
        (i, &b[i])
    }
    fn describe(&self) -> String {
        let name = self.name;
        let n = self.after.len();
        match (self.before.len(), n) {
            (0, 1) => format!("{name} appears"),
            (0, _) => format!("{n} copies of {name} appear"),
            (1, 0) => format!("{name} disappears"),
            (m, 0) => format!("all {m} copies of {name} disappear"),
            (m, 1) if m > 1 => format!("one copy of {name} remains"),
            (m, _) if m != n => format!("there are now {n} copies of {name}"),
            _ if self.reshaped => format!("{name} changes shape"),
            _ => {
                let (i, p) = self.first();
                if self.before[i + 1..] != self.after[i + 1..] {
                    return format!("multiple copies of {name} change");
                }
                let from = self.before[i];
                let subject = if n == 1 {
                    name.to_owned()
                } else {
                    format!("{name} #{}", i + 1)
                };
                let action = if from.color != p.color {
                    "changes colour"
                } else if from.spin != 0. && p.spin == 0. {
                    "stops spinning"
                } else if from.spin == 0. && p.spin != 0. {
                    "starts spinning"
                } else if (from.x, from.z, from.lift) != (p.x, p.z, p.lift) {
                    "moves"
                } else {
                    "changes"
                };
                format!("{subject} {action}")
            }
        }
    }
}
impl Environment {
    pub fn landmark_focus(&self, old: &Self) -> Option<glam::Vec2> {
        if self.landscape.landmarks == old.landscape.landmarks {
            return None;
        }
        let change = landmark_changes(&old.landscape, &self.landscape).next()?;
        let (_, p) = change.first();
        Some(glam::vec2(p.x, p.z))
    }
    /// A single recipe travels with a seed. A map pack may instead supply
    /// different recipes under named profiles and an optional '*' fallback.
    fn decode(bytes: &[u8], layer: Option<&str>) -> anyhow::Result<Profiles> {
        let mut input: serde_json::Value = serde_json::from_slice(bytes)?;
        let profiles: Profiles = if let Some(profiles) = input.get_mut("profiles") {
            let entries = serde_json::from_value(profiles.take())?;
            ensure!(
                input.as_object().unwrap().len() == 1,
                "Put all named recipes inside profiles"
            );
            entries
        } else {
            ensure!(
                input.get("sky").is_some()
                    || input.get("lens").is_some()
                    || input.get("landscape").is_some()
                    || input.get("fold").is_some()
                    || input.get("stairs").is_some()
                    || input.get("mezzanine").is_some()
                    || input.get("shower").is_some(),
                "Expected a landscape, sky, shower or profiles"
            );
            // Scope a single import to the requested scene. A screenshot of
            // an inner dream builds its parents first, and their much larger
            // footprints can legitimately cover a station landmark.
            let name = match layer
                .unwrap_or("hotel")
                .rsplit('/')
                .next()
                .unwrap_or_default()
            {
                "hotel" => "hotel",
                "platform" => "rail",
                "archive" => "conservatory",
                guest => crate::data::NAMES
                    .iter()
                    .copied()
                    .find(|who| who.eq_ignore_ascii_case(guest))
                    .context("Choose hotel, platform, archive or a named guest")?,
            };
            BTreeMap::from([(name.to_string(), serde_json::from_value(input)?)])
        };
        ensure!((1..=64).contains(&profiles.len()), "Supply 1–64 profiles");
        for (name, recipe) in &profiles {
            ensure!(
                !name.trim().is_empty() && name.len() <= 128,
                "Invalid profile name"
            );
            recipe
                .validate()
                .map_err(anyhow::Error::msg)
                .with_context(|| format!("Invalid profile {name}"))?;
        }
        Ok(profiles)
    }
    pub fn load_file(path: &Path, layer: Option<&str>) -> anyhow::Result<()> {
        use std::io::Read;
        let mut bytes = vec![];
        std::fs::File::open(path)?
            .take(2_000_001)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 2_000_000, "Environment file exceeds 2 MB");
        let profiles = Self::decode(&bytes, layer)
            .with_context(|| format!("Invalid environment in {}", path.display()))?;
        OVERRIDES
            .set(profiles)
            .map_err(|_| anyhow::anyhow!("Environment already set"))
    }
    /// No story state or dialogue. This file can be loaded on a different
    /// set, where the generator will fit it to the new footprint.
    pub fn save(&self, seed: u32, path: &Path) -> anyhow::Result<()> {
        ensure!(
            path.extension().is_some_and(|ext| ext == "json"),
            "Use a .json environment file"
        );
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent)?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
        let mut saved = self.clone();
        saved.landscape.seed.get_or_insert(seed);
        // Serialize to a buffer so a design full of points doesn't issue
        // a separate file write for each token. Flush before atomic rename.
        {
            let mut out = std::io::BufWriter::new(&mut tmp);
            serde_json::to_writer(&mut out, &saved)?;
            out.write_all(b"\n")?;
            out.flush()?;
        }
        tmp.persist(path)?;
        Ok(())
    }
    pub fn profile(scene: &str) -> &'static Self {
        static SETTINGS: LazyLock<BTreeMap<String, Environment>> = LazyLock::new(|| {
            let settings: BTreeMap<String, Environment> =
                serde_json::from_str(include_str!("landscapes.json"))
                    .expect("valid landscape recipes");
            for value in settings.values() {
                value.validate().expect("valid landscape parameters");
            }
            settings
        });
        static FALLBACK: LazyLock<Environment> = LazyLock::new(Environment::default);
        Self::customized(scene, SETTINGS.get(scene).unwrap_or(&FALLBACK))
    }
    pub fn customized(scene: &str, authored: &'static Self) -> &'static Self {
        OVERRIDES
            .get()
            .and_then(|s| s.get(scene).or_else(|| s.get("*")))
            .unwrap_or(authored)
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        self.landscape.validate()?;
        self.lens.validate()?;
        crate::transit::validate(&self.motion)?;
        crate::portal::validate(&self.portals, None)?;
        if let Some(r) = self.mobius {
            r.validate()?;
        }
        if let Some(h) = self.lift {
            h.validate()?;
        }
        if let Some(s) = self.strata {
            s.validate()?;
        }
        if let Some(w) = self.cascade {
            w.validate()?;
        }
        if let Some(fold) = self.fold {
            fold.validate()?;
        }
        if let Some(stairs) = self.stairs {
            stairs.validate()?;
        }
        if let Some(shower) = self.shower {
            shower.validate()?;
        }
        self.sky.validate()
    }
    // Only the Architect gets a technical receipt. Witnesses and the HUD
    // get the short observation below, and a scheduled change gets neither
    // until its trigger actually fires.
    pub fn receipt(&self, old: &Self, seed: u32, site: Site) -> String {
        use std::fmt::Write;
        let a = &old.landscape;
        let b = &self.landscape;
        let mut note = crate::transit::receipt(&old.motion, &self.motion);
        if a.districts != b.districts
            && let Ok(scene) = survey(seed, site, b)
        {
            for order in b
                .districts
                .iter()
                .filter(|d| !a.districts.contains(d))
                .take(6)
            {
                let count = scene
                    .parcels
                    .iter()
                    .filter(|p| order.matches(p.kind, p.key, p.base))
                    .count();
                let patch = if order.samples.is_empty() {
                    serde_json::to_string(&order.patch).unwrap()
                } else {
                    "individual parcel changes".to_owned()
                };
                let _ = write!(
                    note,
                    " Applied to {count} matching objects in {}: {patch}.",
                    order.target
                );
            }
        }
        if a.landmarks != b.landmarks {
            for edit in landmark_changes(a, b) {
                let count = edit.after.len();
                let moving = edit
                    .after
                    .iter()
                    .filter(|p| p.spin != 0. || p.bob != 0.)
                    .count();
                let _ = write!(note, " {} · {count} total, {moving} moving.", edit.name);
            }
        }
        note
    }
    pub fn impact(&self, previous: &Self) -> crate::vigilance::Impact {
        use crate::vigilance::Impact::*;
        let a = &previous.landscape;
        let b = &self.landscape;
        let folded = self.fold != previous.fold && self.fold.is_some_and(|f| f.angle.abs() > 45.);
        let changed = b.districts.iter().filter(|d| !a.districts.contains(d));
        let inverted = changed.clone().any(|d| {
            let full = d.target == "building" && d.area.is_none();
            full && std::iter::once(&d.patch)
                .chain(d.samples.values())
                .any(|p| {
                    p.roll.is_some_and(|r| r.abs() > 75.)
                        || p.pitch.is_some_and(|r| r.abs() > 75.)
                        || p.lift.is_some_and(|h| h > 7.)
                        || p.hidden == Some(true)
                })
        });
        let landscape_lost = a.town > 0.5 && b.town == 0.;
        if folded && (inverted || landscape_lost) {
            return Catastrophic;
        }
        if inverted
            || folded
            || landscape_lost
            || (a.water - b.water).abs() > 9.
            || a.landmarks != b.landmarks
                && b.landmarks
                    .iter()
                    .filter(|l| !a.landmarks.contains(l))
                    .any(|l| l.placements.iter().any(|p| p.scale > 7. && p.lift > 4.))
        {
            return Impossible;
        }
        if self.sky.bodies != previous.sky.bodies
            || b.brushes != a.brushes
            || b.districts != a.districts
            || b.landmarks != a.landmarks
            || self.stairs != previous.stairs
            || self.mobius != previous.mobius
            || self.strata != previous.strata
            || self.lift != previous.lift
            || self.cascade != previous.cascade
        {
            return Odd;
        }
        Ordinary
    }
    pub fn describe(&self, old: &Self) -> String {
        let a = &old.landscape;
        let b = &self.landscape;
        let mut changes = Vec::new();
        if self.fold != old.fold {
            changes.push(match self.fold {
                Some(f) if f.angle > 120. => "the horizon rolls overhead",
                Some(f) if f.angle > 0. => "the streets turn skyward",
                Some(f) if f.angle < 0. => "the streets fall away",
                _ => "the horizon lies flat again",
            });
        }
        if self.lift != old.lift {
            changes.push(match (self.lift, old.lift) {
                (None, _) => "the extra hotel floors fold away",
                (Some(_), None) => "the same lobby opens onto five floors",
                _ => "the lift changes finish",
            });
        }
        if self.strata != old.strata {
            changes.push(if self.strata.is_some() {
                "three hotel galleries turn up the walls"
            } else {
                "the three galleries fade"
            });
        }
        if self.mobius != old.mobius {
            changes.push(if self.mobius.is_some() {
                "a promenade twists onto its underside"
            } else {
                "the twisted ribbon fades"
            });
        }
        if self.cascade != old.cascade {
            changes.push(match (old.cascade, self.cascade) {
                (_, None) => "the endless aqueduct recedes",
                (Some(a), Some(b)) if a.flow * b.flow < 0. => "the waterwheel turns back",
                (_, Some(b)) if b.flow == 0. => "the waterfall hangs in midair",
                _ => "a waterfall feeds its own source",
            });
        }
        if self.stairs != old.stairs {
            changes.push(if self.stairs.is_some() {
                "a staircase returns to its own landing"
            } else {
                "the endless stair dissolves"
            });
        }
        if self.shower != old.shower {
            changes.push(
                self.shower
                    .map_or("the familiar weather returns", |s| s.appearance()),
            );
        }
        if a.districts != b.districts {
            let change = b.districts.iter().rev().find(|s| !a.districts.contains(s));
            changes.push(match change {
                None => "the scenery settles back into place",
                Some(v) if !v.samples.is_empty() => "the scenery forms a new pattern",
                Some(v) if v.patch.hidden == Some(true) => "part of the landscape disappears",
                Some(v)
                    if [v.patch.roll, v.patch.pitch]
                        .iter()
                        .flatten()
                        .any(|a| (a.abs() % 360. - 180.).abs() < 0.1) =>
                {
                    if v.target == "building"
                        && v.area.is_none()
                        && v.patch.lift.is_some_and(|n| n > 0.)
                    {
                        if v.patch.bob.is_some_and(|n| n > 0.) {
                            "the buildings bob upside down in midair"
                        } else {
                            "the buildings hang upside down in midair"
                        }
                    } else {
                        "part of the landscape turns upside down"
                    }
                }
                Some(v) if v.patch.roll.is_some() || v.patch.pitch.is_some() => {
                    "the scenery tilts on its axis"
                }
                Some(v) if v.patch.lift.is_some() || v.patch.bob.is_some() => {
                    "part of the landscape shifts in the air"
                }
                Some(v) if v.patch.spin.is_some() => "the scenery starts to turn",
                _ => "the scenery outside changes",
            });
        }
        let landmarks;
        if a.landmarks != b.landmarks {
            landmarks = landmark_changes(a, b)
                .map(|c| c.describe())
                .collect::<Vec<_>>()
                .join(", ");
            if !landmarks.is_empty() {
                changes.push(landmarks.as_str());
            }
        }
        if a.fields.rise != b.fields.rise {
            changes.push("the terrain folds into a new relief");
        }
        if a.fields.town != b.fields.town {
            changes.push("the streets rearrange themselves");
        }
        if a.fields.forest != b.fields.forest {
            changes.push("the forest moves");
        }
        if a.seed != b.seed {
            changes.push("the valley takes a new shape");
        }
        if a.highlands != b.highlands {
            changes.push(if a.highlands.ranges != b.highlands.ranges {
                "the mountain ridges shift"
            } else if a.highlands.offset != b.highlands.offset {
                "the hills roll across the valley"
            } else {
                "the hills take a new shape"
            });
        }
        if a.brushes != b.brushes || a.relief != b.relief {
            changes.push(if b.brushes.len() > a.brushes.len() {
                if b.brushes.last().is_some_and(|s| s.rise < 0.) {
                    "a depression opens in the land"
                } else {
                    "the ground rises"
                }
            } else {
                "the hills change shape"
            });
        }
        if a.water != b.water {
            changes.push(if b.water > a.water {
                "the water rises"
            } else {
                "the water recedes"
            });
        }
        if a.current != b.current || a.waves != b.waves || a.clarity != b.clarity {
            changes.push("the water changes");
        }
        if a.bridges != b.bridges || a.crossings != b.crossings {
            changes.push("the river crossings change");
        }
        if a.river != b.river {
            changes.push(if b.river == 0. {
                "the riverbed fills in"
            } else {
                "the river changes course"
            });
        }
        if a.town != b.town || a.height != b.height || a.modern != b.modern {
            changes.push(if b.town == 0. {
                "the town disappears"
            } else if a.town == 0. {
                "a town appears"
            } else {
                "the skyline changes"
            });
        }
        if a.canopy != b.canopy {
            changes.push(if b.canopy > a.canopy {
                "leafy crowns spread over the hills"
            } else {
                "pines take over the woods"
            });
        }
        if a.rocks != b.rocks {
            changes.push(if b.rocks > a.rocks {
                "rocks break the surface"
            } else {
                "the rocks recede"
            });
        }
        if a.forest != b.forest || a.clearing != b.clearing {
            changes.push(if b.forest > a.forest || b.clearing < a.clearing {
                "trees crowd the slopes"
            } else {
                "the woods thin out"
            });
        }
        if a.ground != b.ground
            || a.lake != b.lake
            || a.leaves != b.leaves
            || a.lights != b.lights
            || a.facade != b.facade
            || a.roof != b.roof
        {
            changes.push("the colours of the valley change");
        }
        let s = &self.sky;
        let old = &old.sky;
        if s.bodies != old.bodies {
            changes.push(if s.bodies.len() > old.bodies.len() {
                "new worlds hang overhead"
            } else {
                "the planets shift"
            });
        }
        if s.aurora != old.aurora {
            changes.push(if s.aurora > old.aurora {
                "an aurora ripples overhead"
            } else {
                "the aurora fades"
            });
        }
        if s.daylight != old.daylight {
            changes.push(if s.daylight > old.daylight {
                "day breaks"
            } else {
                "night falls"
            });
        }
        if s.haze != old.haze {
            if changes.is_empty()
                && s.moon == old.moon
                && s.azimuth == old.azimuth
                && s.elevation == old.elevation
                && s.clouds == old.clouds
                && s.drift == old.drift
                && s.horizon == old.horizon
                && s.zenith == old.zenith
                && s.range_yaw == old.range_yaw
                && s.stars == old.stars
                && s.tint == old.tint
                && s.ridges == old.ridges
            {
                if s.haze > old.haze && s.haze >= 2.2 {
                    return "Thick smoke and haze drift through the room.".into();
                } else if s.haze > old.haze && s.haze > 1.05 {
                    return "Haze drifts through the room.".into();
                } else if s.haze < old.haze && old.haze >= 2.2 {
                    return "The smoke clears from the room.".into();
                }
            }
            changes.push(if s.haze > old.haze {
                "mist rolls in"
            } else {
                "the air clears"
            });
        }
        if s.moon != old.moon || s.azimuth != old.azimuth || s.elevation != old.elevation {
            changes.push(if s.moon == 0. {
                "the moon vanishes"
            } else {
                "the moon changes overhead"
            });
        }
        if s.clouds != old.clouds || s.drift != old.drift {
            changes.push(if s.clouds == 0. {
                "the clouds clear"
            } else if s.clouds > old.clouds {
                "clouds gather"
            } else {
                "the clouds shift"
            });
        }
        if s.horizon != old.horizon
            || s.zenith != old.zenith
            || s.range_yaw != old.range_yaw
            || s.stars != old.stars
            || s.tint != old.tint
            || s.ridges != old.ridges
        {
            changes.push("the horizon changes");
        }
        let last = changes.pop().unwrap_or("the landscape shifts");
        if changes.is_empty() {
            format!("Outside, {last}.")
        } else {
            format!("Outside, {} and {last}.", changes.join(", "))
        }
    }
}

pub const TOOLS: &str = r#"Invent moving objects (also inventions absent from the kit) with animate("name",parts,route,options). Use custom geometry just like craft; instead of parts, may also use "train" (sleeper), "tank", "piano", "car", "chair", "tree", "camera", "bench" etc. A new vehicle is separate from the platform timetable. Example animate("Midnight","train","street",{speed:8,rails:true}). "street" or "bridge" finds an actual clear road and takes the player to watch it unless watch:false. "aisle" is the room's centre. Or use [[x,y,z],...] heights above ground, or [x,y,z] to hover in place. Use ground:false for absolute Y. +Z faces forward. travel:"shuttle" returns, "loop" closes 3+ points, "once" stops. Optional smooth,ground,face,solid,rails booleans; speed m/s (negative reverses), scale, yaw degrees, lift metres, count, spacing, spin degrees/s, bob metres, frequency Hz, delay seconds, start metres. For living creations include joint([parts],{pivot:[x,y,z],axis:[0,1,0],swing:25,spin:0,slide:[0,.2,0],frequency:.6,phase:0}) among parts for moving appendages. Use rate:0 to start paused. retime(name,{rate:1}) resumes joints, spin and travel from the exact pose, rate:0 pauses. For a single-point motion, retime(name,{lift:2,seconds:.7}) slides up. To attach moving parts to a craft p, animate(name,joints,[p.x,0,p.z],{mount:p,solid:false,rate:0}). joint() does NOT translate parts. A joint at y=2 needs parts at y=2 too. For parts built around a hinge at [0,2,0], prefer socket([0,2,0],parts,{axis:[0,0,1],swing:20}) with parts around [0,0,0]. Negative Y works. Seat an axle in bearings along its axis. Leave the whole swept arc clear of stationary supports, including at the quarter turn. If a frame would obstruct the turn, mount it on the same joint. radial(6,.15,socket(...)) rotates all six pivots and their axes around Y. For rotating machinery animate a body with spin:30 and include its spinning sockets alongside it in the same parts array. Never nest joints inside each other. For a hinged or sliding part that moves ONCE and stays put, start at rest with animate("Fin",[socket(...)],[p.x,0,p.z],{mount:p,pose:0,solid:false}) then servo("Fin",1,.6) in a handler. The fraction 0–1 drives signed swing/slide/pulse over 0–30 dream seconds (default .6). Zero returns it to rest. For barriers, decks and doors, use solid:true BOTH on animate and on the load-bearing socket or joint. Keep solid:false for trim. Leave an opening in the stationary frame. Check the closed and open shapes for interference. For a reveal put the cover and contents on DIFFERENT sockets of the same servo: socket(hinge,cover,{axis:[1,0,0],swing:-105,during:[0,.48]}), socket(inside,contents,{stowed:.06,during:[.48,1]}). The cover swings clear first. Contents built full size around their base then expand from 6% inside the cavity. Reverse closes safely. Omit pose for continuous oscillation. For animate, hinges(sockets,(p,i)=>parts,{axis:[0,0,1],swing:12,frequency:.6,stagger:35}) makes independent joints at 1–16 XYZ sockets. Build each appendage starting at p. Stagger is the phase difference in degrees. Offset overlapping moving panels in depth. Living objects must have at least one articulated joint for each independent motion. Give them actual breathing, flapping, swaying or spinning parts in addition to moving the whole body. Optional joint {pulse:.1} scales by ±10%, {flex:.24} bends a trailing soft appendage in waves away from pivot Y. Use smooth curves of 8–16 points for soft filaments, complementary phases, small asymmetric details and restrained emission. Attach pieces organically. When making a floating creation in this room, use the literal route "aisle", with lift:3.2, travel:"shuttle", solid:false and face:false. For a luminous surface use opal, fluted("opal#FAAB82",profile,{rib:"gold",beads:"light"}). For soft filaments dangling from a circular edge, include fringe("light#D9F9FF",radius,y,length,{count:15,gauge:.022,flare:.18,curl:28,flex:.19,frequency:.38}) directly in the animate parts array. It creates 3 flexible joints, 3–36 curved tapering streamers fixed at radius and y. Use phases in degrees (120,240), not radians. The aisle fits aerial pieces to clear hanging fixtures with the full range of motion. Use lift > 1.8 to fly over heads. Design unfamiliar objects as a hero prop. Start with the subject's silhouette, proportions, joints and negative spaces. Use a curved skin (turn, loft, grid or sweep), fitted seams on its visible skin (vane for petal or feather panels, never run trim inside a solid centerline), nested details and several independently moving groups. Give every repeated feature visible count and spacing. Use loops or radial(count,0,part) around a shared origin for many precisely fitted copies, strands for fine filaments. Measure radii carefully: oval accepts full size, hoop and turn take radii. Connect each limb or mechanical part at its pivot. Model intricate subjects from scored panels, ribbed surfaces, inlaid metals, moving trim and a few genuine contact points. Avoid stray splines, unconnected plates, oversized rings, single rods for plural features and placeholder proxies. Think through all three views before submitting one rule. Use retime("name",{speed:0,route:...,parts:...}) with just changed settings, eraseMotion(name), watch(name) or clearMotion(). Do not invoke arbitrary functions on each frame.
Use alter("chair.3",{lift:1.8,yaw:40,scale:1.2,color:0xc38339}) or alter("car",{hidden:true}) for prebuilt fixtures, restoreFixture("car") or restoreFixture() to undo. IDs are group.index (1-based order in fixtures) or the group alone for all. Prefer aimedFixture for "that". All groups accept color, roughness and metal 0–1, glow 0–8. On floor and wall optionally texture "wood","stone","plain","velvet","plaster". removable or movable groups support hidden. Movable also supports scale 0.1–8, yaw degrees, lift 0–12 and x,z for one id. Props listed in props are separate. moveProp(assetOrDesign,oldX,oldZ,newX,newZ), styleProp(assetOrDesign,x,z,patch) for tint, scale, lift or yaw of a static prop or craft. Dynamic props (gift, case, candelabra, dragon) support moveProp, not styleProp.
Edit the real landscape at any depth. Combine calls creatively. landscape({town:0,forest:1,water:0.6}) patches w.environment.landscape. Only pass changed keys from this list. seed (integer), relief (0–3), water (level change in metres −36..36, capped below deck), river (half-width 0–24 m), bridges ("auto" near towns, "none", "stone", "garden" arched timber), crossings (optional ordered [{x, style}] for 1–6 custom bridges, x in ±84 m. [] restores seeded sites), current (−3..3 m/s, negative flows west), waves (0 mirror smooth to 3 rough, default 1), clarity (0.05..32 m, higher reveals the bed), town or forest (density 0–1), height (building scale 0.25–4), canopy (0 all pine, 1 broadleaf), rocks (coverage 0–1), modern (0 old town, 1 glass towers), clearing (tree setback 0–74 m), ground/leaves/lake/lights/facade/roof (0xRRGGBB, null to return facade/roof to varied palettes). sculpt(x,z,radius,rise) reshapes hills or cuts valleys in the exterior, radius 2–96, rise −48..48. Use view.terrainHitXYZ for pointing. Otherwise choose a sample ahead with enough clearRadius and liftOverRidge, usually 30–65m from player. If blockedBySet, mention where to look outside. undoSculpt() or clearSculpt().
mountains({spacing:72,ruggedness:.73,bearing:55,offset:[0,0]}) patches the real hills: spacing 24–160m, ruggedness 0 rolling to 1 craggy, bearing clockwise from north, offset in x,z metres ±2048, optional seed independent of town. landscape({relief:1.6}) scales the natural hills (0 flat to 3). For individual connected chains call ridge("Spine",[[-52,-63],[0,-75],[37,-60]],19,27,85) with up to 16 [x,z] points within ±152m, half-width 4–85m, rise ±48m (negative for ravines), optional seed. Repeat name to replace, moveRidge("Spine",5,-2) to shift, removeRidge("Spine") to erase. Up to 8 ranges per layer. They still work over relief:0.
For custom geography write a continuous height function in metres like mapField("rise",(x,z)=>7*Math.sin(Math.hypot(x,z)*.25)) to add ±48m to terrain. Or mapField("town",(x,z)=>x>0?0.88:0) or mapField("forest",fn) to set density locally (0–1) instead of global. Functions sample every 4m out to ±112. clearField("rise") etc. Clear river and relief for a blank canvas.
Bend the entire district with fold({azimuth:0,angle:180,radius:18,offset:2,seconds:5}). Everything optional. North 0, east 90. Angle ±180 degrees. Radius 8–128m. Offset 0–138m from deck edge. Duration 0–60s in this dream. Gravity follows the folded ground. Do NOT call roam("hinge") or move the player's camera when folding unless the player explicitly asks to go outside or walk to the fold — fold in place from their current perspective so the city stays folded while they watch. Coordinates always refer to the unfolded map. unfold() reverses. Use timeScale(.2) to slow the whole visit separately from w.gravity=.2.
portal([x,z,yawDegrees],[x,z,yawDegrees],{width:2,height:2.8}) links two clear places in THIS room. Freestanding, walk through either way. A speaker at +Z faces a yaw 0 entrance. For a repeating corridor along Z use portal([0,2,0],[0,7.8,180]) in the ballroom. Keep both sides accessible. changePortal(zeroBasedIndex,patch), erasePortal(index), clearPortals().
Use animate("Folded light",tesseract(),[0,0,2]) for a real optically projected 4D rotation. tesseract({planes:[["xw",0,30],["yz",15,-24]],colors:[0x8cfbfc,0xff8b48,0xffcc7e]}) or hyperwire(verticesXYZW,edges,planes,center=[0,1.63,0],scale=.5,radius=.02,distance=4) replace a motion body. Up to 96 vertices inside eye distance, 48 edges [i,j,rgb24], 12 [axes,phaseDeg,degPerSec]. Optical only.
fifthLift({brass:0xce8851}) visits a hotel of 125 lobbies sharing 25 sites. From 111, east north west south reaches 211, reversing that walk reaches 511. Gold arrows lead to 211 and cyan ones home. onRoom(211,"timeScale(.25)") fires on entering the actual lobby. Use fifthLift({},false) to edit without travelling, roam("lift") to visit, clearLift() to remove.
Inside animate, gears("gold",[-.3,.1,.4],[.19,-.08,.4],{teeth:[18,12],spin:36}) returns two meshing joints. Shared tooth pitch, pivots and opposite speeds are automatic. Give two centres on the same Z plane or axis:[x,y,z] perpendicular to their line. Use 12–24 teeth each, mount both hubs and leave room for 50–82 parts. To attach details to flared volute v, v[2*j+2].form.path[9] is plate j's crest before placement, numbered from the broad end. Add the centre if unrotated. Reuse this point as the hinge pivot.
For a new solid on the room floor, give animate a point [x,z] or a path of points. Leave room for the whole shape. Placement may shift them together to nearby clear floor. Use fit:false for a fixed position or route and ground:false for flight.
Keep each body or joint at 48 parts or fewer. Each motion can use up to 16 joints and 256 parts. All motions together can use 768 parts, 950k triangles and 4096 collision shapes. Use loops for repeated detail and keep the entire rule within 12 KiB.
onAlign(name,eye,target,joins,code) runs once after the player sees a moving perspective illusion fit together for 15 dream ticks. Supply world [x,y,z] for the eye and look target, and seams as lists of zero-based [joint,part,pathPoint] addresses on simple rigid rods. Example [[[0,1,0],[1,2,1]],[[0,1,1],[1,2,0]]] requires both pairs to overlap from the marked view. Use one moving copy, 64 points maximum. Place pieces at different depths along the same rays and pulse around the eye to preserve alignment.

mezzanine(true) opens the wedding ballroom above you. Press E at the red stair left of the garden or use roam("mezzanine") to stand at its foot. Walk forward to climb. Gravity follows the steps all the way to the inverted dancers. E returns to the original floor. mezzanine(false) restores the room.
strata({radius:8,width:6.4,snow:1}) visits three perpendicular hotel galleries. Walk forward or backward across each bend as gravity turns with the floor. Set radius 7–12 m, width 5–8 m, snow 0–2, guests 0–18 (default 12), center:[x,z], baseY, yaw, seed, stone or brass. Use strata({},false) to build without visiting, roam("strata") to visit or clearStrata() to remove.
mobius({radius:11,width:3.6,handedness:1}) puts you on a twisting path where gravity follows your feet. Walk forward one lap to return upside down, two to return upright. waterLoop({flow:1}) visits a circular aqueduct where water falls back into its own source. reverseWater() reverses it. flow 0 freezes. Both accept optional center:[x,z], baseY, yaw, brass and stone. Pass false as a second argument to build without travelling, use roam("mobius") or roam("cascade") to visit, clearMobius() or clearWaterLoop() to remove.
stairs() makes an endless staircase and puts you on it. Four flights, every turn leads back to the same landing. Optional stairs({side:10,width:2.4,steps:18,rise:.16,stone:0xffe0b1,brass:0xba8053,yaw:0}). Side 8–20m, width 1.6–3.2, 8–64 steps per flight with (side-width)/steps >=.24, rise .08–.22m. clearStairs() removes. roam("stairs") returns to it, returnInside() or E leaves it.
If the player asks to go outside, walk the bridge or visit the landscape, use roam("outside"), roam("bridge"), roam("forest"), roam("street"), roam("water") for walking on water, roam("building.14") or roam("name of landmark"). roam(x,z,walkOnWater=false) projects the player at ground level within radius 91, near the requested point if blocked. Never use this for a change of scenery alone. While projected, point, sculpt and build with landmark and outside; the body remains inside. returnInside() or player E returns. You can build and roam in one call.
For existing outdoor scenery use outside("building",{roll:180,lift:12,bob:2},[0,-49,19]) on a circle [x,z,radius] in metres, omit circle for all. Target building, tree, bridge, lamp, bench, rock, grass or a single aimedOutside like "building.35". Patches merge: hidden bool, color RGB, dx/dz ±90m, lift -12..64m, scale .05..5, stretch height .1..5, yaw/pitch/roll degrees ±720, spin ±180 deg/s, bob 0..20m. restoreOutside(target) clears that target's patches; restoreOutside() resets all such edits.
Vary existing lots with outsideEach("building",({x,z},i)=>({lift:9+7*Math.sin(x*.15+z*.08),spin:i%2?12:-12})). Use a group, a pure function (item,i,n) returning an outside patch or null to skip, optionally [x,z,radius]. Original x,z, bottom y, height, stable id and numeric key. i is zero-based in key order, n the count. One snapshot of your final map. Limit 48 KiB total, use outside for shared fields.
Invent outdoor forms with landmark("name",x,z,scale,[parts],{yaw:0,lift:0,spin:0,bob:0}). Same local parts as craft. Up to 6 designs and 80 placements. Use a fresh name, reusing it replaces ALL copies. Stay outside deck and tracks, within 102m of origin. Scale 0.1–24, yaw degrees, lift 0–60 metres above terrain/water, spin ±180 degrees/sec, bob 0–12 metres. Example: landmark("Halo",0,-56,10,[hoop("light#ff8646",[0,1.5,0],1.3,.056)],{lift:7,bob:2}). Copy with echoLandmark(name,x,z,scale,options). Use craft indoors.
For "that one" use aimedLandmark.name and its 1-based index. adjustLandmark(name,{x,z,scale,lift,yaw,spin,bob,color},index) patches supplied keys, color RGB or null for original finishes. eraseLandmark(name,index) removes just one. Omit index for all copies, clearLandmarks() removes every design. reshapeLandmark(name,parts=>[...parts,oval("light",[0,2,0],[.2,.2,.2])],index,"New name") changes geometry in place. Return an array of local parts. Give a unique fourth argument when reshaping one of several copies. Omit both final arguments to reshape all.
shower("petals",{color:0xffe8cf,wind:[1,0],density:.8,scale:1,speed:1,lightning:0}) sets real outdoor weather. Choose snow, rain, petals, ash, embers (rise), stars. Options are optional. Wind [x,z] in metres/sec ±20. Density 0–2, scale .2–5, speed -3 to 3 (zero freezes, negative reverses), lightning 0–2. storm({density:1.6,wind:[7,-4]}) brings rain, clouds, wind gusts and lightning together. clearWeather(). Use roam("outside") too if asked to stand in it. Guests seek shelter from heavy weather. Decorative embers do not ignite fuel.
Change the art style of this whole dream with lens({style:"ink"}). Available styles: natural, afterglow, stained_glass, cyanotype, ink, gouache, noir, gilded, neon, sodium (the dark amber film print of The Batman). Keep the same people and geometry. "natural" removes stylization.
lens("anamorphic") films the dream through detuned anamorphic cinema glass: crisp in the middle, soft curved sides, tall oval lights with split colours, horizontal flares and grain. It works over every art style and never changes the grade. For the whole look of The Batman use lens({style:"sodium",anamorphic:1}). lens("spherical") takes it off. lens({anamorphic:1.5}) sets how strong it is, and null leaves it to the player.
lens("spectral") brings out prismatic glints, lens("clear") turns them off, lens("dream") restores its optics while preserving the current art style, lens("reset") restores this dream’s authored look or lens({prism:1.5,stars:2,bloom:1.1,contrast:1,grain:.8}) patches individual strengths 0 to 3. prism controls chromatic aberration and dispersion, stars control diffraction, bloom controls halation.
sky({daylight:0,aurora:1,moon:7,tint:0x98ffcc}) patches w.environment.sky. daylight 0–1, moon size 0–18, stars 0–6, haze 0–4 (default 1; values 1.8–4 fill indoor rooms with thick swirling volumetric smoke/fog as well as outdoor mist), ridges 0–2.5 (0 flat), range_yaw ±360, aurora 0–3, clouds 0–1, drift ±30°/sec. Set horizon and zenith RGB for a unique gradient (null resets). planet(azimuth,elevation,size,color,rings=false) adds a disk with size 0.25–28, up to 5. clearPlanets(). Sky and planet azimuth in degrees is 0 north (-Z), 90 east, elevation 0–90. resetEnvironment() restores the visit's original landscape and sky. Indoor objects and the playable deck stay separate. Combine immediate edits in ONE call. On a tool error, read it and retry the complete corrected body up to twice. Only a successful result commits changes."#;
