use super::Depth;
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Book {
    pub title: String,
    pub subject: String,
    pub keeper: String,
    pub helper: String,
    pub objective: String,
    pub introduction: String,
    pub off_camera: String,
    pub after: String,
    pub memory: String,
    pub idea: String,
    pub complete: String,
    pub missed: String,
    pub platform: Room,
    pub archive: Room,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneStyle {
    Rail,
    Conservatory,
    Pavilion,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    pub title: String,
    pub host: String,
    pub style: SceneStyle,
    pub seconds: u32,
    pub objective: String,
    pub after: String,
    pub leave: String,
    pub introduction: String,
    #[serde(default)]
    pub missing_front: String,
    #[serde(default)]
    pub missing_back: String,
    pub entry: [f32; 3],
    /// Walkable XZ rectangle, in the order left, back, right, front.
    pub bounds: [f32; 4],
    pub places: BTreeMap<String, Place>,
    pub cast: Vec<Resident>,
    pub props: Vec<Fixture>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Place {
    pub at: [f32; 2],
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub note: String,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resident {
    pub who: String,
    pub role: String,
    pub identity: String,
    pub stops: Vec<String>,
    pub dwell: f32,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub kind: String,
    pub at: [f32; 3],
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub seed: u32,
    #[serde(default)]
    pub decorative: bool,
}
impl Room {
    pub fn contains(&self, [x, z]: [f32; 2]) -> bool {
        let [a, b, c, d] = self.bounds;
        x >= a && x <= c && z >= b && z <= d
    }
    pub fn resident(&self, name: &str) -> Option<&Resident> {
        self.cast.iter().find(|p| p.who.eq_ignore_ascii_case(name))
    }
    pub fn validate(&self) -> Result<(), String> {
        let [x, z, yaw] = self.entry;
        if !self.contains([x, z])
            || !yaw.is_finite()
            || !(1..=3600).contains(&self.seconds)
            || self.props.len() > 96
        {
            return Err(format!("Invalid entry or clock in {}", self.title));
        }
        let mut names = HashSet::new();
        for (id, place) in &self.places {
            if !self.contains(place.at) {
                return Err(format!("Unreachable stop {id}"));
            }
        }
        for person in &self.cast {
            if !names.insert(person.who.to_lowercase())
                || (person.stops.is_empty() || person.stops.len() > 20)
                || !(1.0..=60.).contains(&person.dwell)
            {
                return Err(format!("Invalid actor schedule for {}", person.who));
            }
            for id in &person.stops {
                if !self.places.contains_key(id) {
                    return Err(format!("Unknown destination {id} for {}", person.who));
                }
            }
        }
        if self.resident(&self.host).is_none() {
            return Err(format!("Missing host for {}", self.title));
        }
        Ok(())
    }
}
impl Book {
    pub fn standard() -> Self {
        Self::read(include_str!("../in_frame.json")).expect("invalid bundled story")
    }
    pub fn read(source: &str) -> Result<Self, String> {
        let book: Self = serde_json::from_str(source).map_err(|e| e.to_string())?;
        book.platform.validate()?;
        book.archive.validate()?;
        if book.subject == book.keeper
            || book.subject == book.helper
            || book.keeper == book.helper
            || book.platform.host != book.subject
            || book.archive.host != book.keeper
            || book.platform.resident(&book.keeper).is_none()
            || book.platform.resident(&book.helper).is_none()
        {
            return Err("Each role needs its own resident".into());
        }
        for (scene, ids) in [
            (
                &book.platform,
                &[
                    "camera", "subject", "keeper", "shutter", "window", "bell", "exit",
                ][..],
            ),
            (
                &book.archive,
                &["lamp", "negative", "caption", "sheet", "cabinet"][..],
            ),
        ] {
            for &id in ids {
                if !scene.places.contains_key(id) {
                    return Err(format!("Missing {id} in {}", scene.title));
                }
            }
        }
        Ok(book)
    }
    pub fn room(&self, depth: Depth) -> Option<&Room> {
        match depth {
            Depth::Hotel | Depth::Memory => None,
            Depth::Platform => Some(&self.platform),
            Depth::Archive => Some(&self.archive),
        }
    }
    pub fn next(&self, depth: Depth) -> Option<&Room> {
        match depth {
            Depth::Hotel => Some(&self.platform),
            Depth::Platform => Some(&self.archive),
            Depth::Archive | Depth::Memory => None,
        }
    }
}
