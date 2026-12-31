//! A continuous, seeded watershed around a playable site. All measurements
//! are metres, Y up. Nothing here knows a room name, mission, or renderer.
//! A site can reserve a level footprint and a running line for e.g. a train.
//! Ground samples, water depth, lights, streets, trees and building footings
//! come from the same field. Renderers can batch the repeated pieces by kind.
mod current;
pub use current::{CURRENT_SIDE, Current};
mod district;
#[cfg(test)]
mod tests;
pub use district::{Adjustment, District, ExteriorAnchor, KINDS as OUTSIDE, Parcel, Target};
mod fields;
mod fold;
pub use fields::{Fields, SIDE};
pub use fold::{Bend, FOLD, Fold};
mod foreshore;
mod foundation;
mod highlands;
mod horizon;
pub use highlands::{Highlands, Ridge};
mod landmarks;
mod outskirts;
pub use landmarks::{Anchor, Assembly, Landmark, Placement};
mod riparian;
mod settlement;
mod sky;
mod towers;
pub use outskirts::{Outskirts, bird, farmhouse, gondola, spruce};
pub use sky::{Body, MAX_BODIES, Sky};
mod traverse;
mod trees;
pub use traverse::{Ground, Span, WALK_LIMIT};
mod understory;
use crate::{Asset, Part, Vertex};
use glam::{Mat4, Quat, Vec2, Vec3, vec2, vec3};
use serde::{Deserialize, Serialize};
pub use understory::{broadleaf, far_sedge, outcrop, sedge};

pub const FINISH: &str = concat!(
    include_str!("vista.wgsl"),
    include_str!("vista/township.wgsl")
);
pub const RANGE: f32 = 138.;
const RAIL_HEAD: f32 = 0.275;
const TRACK_HALF: f32 = crate::line::HALF_GAUGE + 0.11;
const HALF: usize = 106;
const PAVED: f32 = 6.6;
const N: usize = 2 * HALF + 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Site {
    pub center: Vec2,
    pub half: Vec2,
    /// Height of the playable deck above the nominal waterline.
    pub drop: f32,
    /// X centre, half width and bed elevation of an optional through line.
    pub corridor: Option<[f32; 3]>,
}
impl Site {
    pub fn new(center: Vec2, half: Vec2, drop: f32) -> Self {
        Self {
            center,
            half,
            drop,
            corridor: None,
        }
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.center.is_finite()
            || !self.half.is_finite()
            || self.half.min_element() < 0.25
            || (self.center.abs() + self.half).max_element() > 112.
            || !(0. ..=48.).contains(&self.drop)
        {
            return Err(
                "The site needs finite half extents of at least 0.25m, within ±112m and a drop of 0–48m",
            );
        }
        if let Some([x, w, y]) = self.corridor
            && (!(0.25..=48.).contains(&w)
                || !(0. ..=112.).contains(&(x.abs() + w))
                || !(-48. ..=0.).contains(&y))
        {
            return Err("Check the corridor width, position and elevation");
        }
        Ok(())
    }
    /// Place the sleeper train with its wheel treads on the running surface.
    pub fn train_at(self, z: f32) -> Option<Vec3> {
        self.corridor
            .filter(|[_, w, _]| *w >= TRACK_HALF)
            .map(|[x, _, bed]| vec3(x, bed + RAIL_HEAD - crate::line::TREAD, z))
    }
    fn distance(self, p: Vec2) -> f32 {
        let deck = ((p - self.center).abs() - self.half).max_element();
        self.corridor
            .map_or(deck, |[x, w, _]| deck.min((p.x - x).abs() - w))
    }
}

/// Authored edits are stored in world space. Changing a seed preserves
/// deliberate crests and basins. No dense map or texture has to be saved.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Brush {
    pub x: f32,
    pub z: f32,
    pub radius: f32,
    pub rise: f32,
}

/// Auto follows settlement density. The other styles are independent of
/// development, so inhabited and wild banks can have different crossings.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Bridges {
    #[default]
    Auto,
    None,
    Stone,
    Garden,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Crossing {
    pub x: f32,
    pub style: Bridges,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Landscape {
    pub seed: Option<u32>,
    pub relief: f32,
    pub highlands: Highlands,
    pub water: f32,
    pub river: f32,
    pub bridges: Bridges,
    /// Optional explicit sites in metres. Preserve requested slot numbers
    /// if an upstream crossing is hidden or flooded.
    pub crossings: Vec<Crossing>,
    /// Signed flow rate in m/s, dimensionless wave amplitude and optical
    /// attenuation length in metres. Retained across changes of map seed.
    pub current: f32,
    pub waves: f32,
    pub clarity: f32,
    pub town: f32,
    pub height: f32,
    pub forest: f32,
    /// Fraction of deciduous trees and coverage of exposed rock.
    pub canopy: f32,
    pub rocks: f32,
    pub modern: f32,
    pub facade: Option<u32>,
    pub roof: Option<u32>,
    pub clearing: f32,
    pub ground: u32,
    pub leaves: u32,
    pub lake: u32,
    pub lights: u32,
    pub districts: Vec<District>,
    pub fields: Fields,
    pub brushes: Vec<Brush>,
    pub landmarks: Vec<Landmark>,
}
impl Default for Landscape {
    fn default() -> Self {
        Self {
            seed: None,
            relief: 1.,
            highlands: Highlands::default(),
            water: 0.,
            river: 8.7,
            bridges: Bridges::Auto,
            crossings: vec![],
            current: 0.64,
            waves: 1.,
            clarity: 2.9,
            town: 0.81,
            height: 1.,
            forest: 0.64,
            canopy: 0.37,
            rocks: 0.57,
            modern: 0.,
            facade: None,
            roof: None,
            clearing: 3.15,
            ground: 0x426558,
            leaves: 0x27625a,
            lake: 0x16647c,
            lights: 0xffb25e,
            districts: Vec::new(),
            fields: Fields::default(),
            brushes: vec![],
            landmarks: vec![],
        }
    }
}
impl Landscape {
    pub fn validate(&self) -> Result<(), &'static str> {
        self.check_fields()?;
        landmarks::prepare(self, None)?;
        Ok(())
    }
    /// Small, allocation-free survey of a sightline for level builders.
    /// Use the emitted mesh for exact triangle contacts.
    pub fn profile(&self, seed: u32, site: Site, p: Vec2) -> [f32; 3] {
        let f = Field::new(site, self, seed);
        [f.height(p, f.bank(p)), f.sea, site.distance(p)]
    }
    /// Centre Z and half width of the seeded watercourse before local edits.
    pub fn river_at(&self, seed: u32, site: Site, x: f32) -> (f32, f32) {
        Field::new(site, self, seed).river(x)
    }
    fn check_fields(&self) -> Result<(), &'static str> {
        self.fields.validate()?;
        self.highlands.validate()?;
        if self.districts.len() > 64 {
            return Err("At most 64 outdoor selections. Use a group or radius.");
        }
        if self.crossings.len() > 6 || self.crossings.iter().any(|s| !(-84.0..=84.).contains(&s.x))
        {
            return Err("Choose up to six river crossings, each at x between -84 and 84 metres.");
        }
        let mut bytes = 0;
        for edit in &self.districts {
            edit.validate()?;
            if !edit.samples.is_empty() {
                bytes += serde_json::to_vec(&edit.samples)
                    .map_err(|_| "Invalid parcel samples.")?
                    .len();
                if bytes > 48 * 1024 {
                    return Err(
                        "outsideEach samples exceed 48 KiB. Narrow the area or use outside for shared changes.",
                    );
                }
            }
        }
        for (value, min, max, message) in [
            (self.relief, 0., 3., "relief must be 0 to 3"),
            (
                self.water,
                -36.,
                36.,
                "water offset must be -36 to 36 metres",
            ),
            (
                self.river,
                0.,
                24.,
                "river half width must be 0 to 24 metres",
            ),
            (
                self.current,
                -3.,
                3.,
                "river current must be -3 to 3 metres per second",
            ),
            (self.waves, 0., 3., "wave amplitude must be 0 to 3"),
            (
                self.clarity,
                0.05,
                32.,
                "water clarity must be 0.05 to 32 metres",
            ),
            (self.town, 0., 1., "town density must be 0 to 1"),
            (self.height, 0.25, 4., "building height must be 0.25 to 4"),
            (self.forest, 0., 1., "forest density must be 0 to 1"),
            (self.canopy, 0., 1., "canopy mix must be 0 to 1"),
            (self.rocks, 0., 1., "rock coverage must be 0 to 1"),
            (
                self.modern,
                0.,
                1.,
                "modern building fraction must be 0 to 1",
            ),
            (
                self.clearing,
                0.,
                74.,
                "tree setback must be 0 to 74 metres",
            ),
        ] {
            if !(min..=max).contains(&value) {
                return Err(message);
            }
        }
        if [
            self.ground,
            self.leaves,
            self.lake,
            self.lights,
            self.facade.unwrap_or_default(),
            self.roof.unwrap_or_default(),
        ]
        .iter()
        .any(|&v| v > 0xffffff)
        {
            return Err("landscape colours must be RGB");
        }
        if self.brushes.len() > 24 {
            return Err("at most 24 active landforms");
        }
        if self.brushes.iter().any(|b| {
            !((-120. ..=120.).contains(&b.x)
                && (-120. ..=120.).contains(&b.z)
                && (2. ..=96.).contains(&b.radius)
                && (-48. ..=48.).contains(&b.rise))
        }) {
            return Err("landform centre must be within 120m, radius 2–96m, rise -48 to 48m");
        }
        Ok(())
    }
    pub fn fit(&self, site: Site) -> Result<(), &'static str> {
        site.validate()?;
        landmarks::prepare(self, Some(site)).map(|_| ())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Wall {
        columns: u8,
        floors: u8,
    },
    Glass {
        columns: u8,
        floors: u8,
    },
    Stone,
    Cornice,
    /// Walkable stone tread with a continuous ramp transform.
    Deck,
    /// Timber deck and joinery use the same support transforms as stone.
    Cedar {
        tread: bool,
    },
    /// Diameter in x/z, height in y. The post, caps and mouldings
    /// share one cylindrical mesh.
    Post,
    Iron,
    Lantern,
    Roof,
    Spire,
    Light,
    Pine(u8),
    Broadleaf(u8),
    Rock(u8),
    Reed(u8),
}
impl Piece {
    pub fn is_deck(self) -> bool {
        matches!(self, Self::Deck | Self::Cedar { tread: true })
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Instance {
    pub piece: Piece,
    pub transform: Mat4,
    pub color: u32,
    /// Authored dimensions for a continuous course. A free-standing
    /// piece has [0, 0]. Courses use seed for the station along the span.
    pub course: [f32; 2],
    pub seed: f32,
    pub motion: [f32; 4],
}
#[derive(Default)]
pub struct Vista {
    pub land: Asset,
    pub water: Asset,
    pub parcels: Vec<Parcel>,
    pub instances: Vec<Instance>,
    pub assemblies: Vec<Assembly>,
    site: Option<Site>,
    seed: u32,
    foundations: std::ops::Range<usize>,
    picking: std::sync::OnceLock<district::PickBounds>,
    traversal: std::sync::OnceLock<traverse::WalkMap>,
    stream: std::sync::OnceLock<Current>,
    lanterns: std::sync::OnceLock<Vec<(Vec3, u32)>>,
    flow_rate: f32,
    wave_scale: f32,
}
fn noise(mut n: u32) -> f32 {
    n = n.wrapping_mul(747796405).wrapping_add(2891336453);
    n = ((n >> ((n >> 28) + 4)) ^ n).wrapping_mul(277803737);
    ((n >> 22) ^ n) as f32 / u32::MAX as f32
}
fn fade(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
use crate::model::mix as blend;
fn value(p: Vec2, seed: u32) -> f32 {
    let i = p.floor().as_ivec2();
    let f = p - p.floor();
    let k = f * f * (3. - 2. * f);
    let h = seed
        .wrapping_add((i.x as u32).wrapping_mul(6151))
        .wrapping_add((i.y as u32).wrapping_mul(99991));
    let r = |d| noise(h.wrapping_add(d));
    blend(
        blend(r(0), r(6151), k.x),
        blend(r(99991), r(106142), k.x),
        k.y,
    )
}
fn surface(name: &str) -> Part {
    Part {
        material: name.to_string(),
        color: [1.; 4],
        roughness: 1.,
        metal: 0.,
        emission: 0.,
        vertices: Vec::new(),
        indices: Vec::new(),
    }
}
fn place(
    out: &mut Vec<Instance>,
    piece: Piece,
    p: Vec3,
    size: Vec3,
    yaw: f32,
    color: u32,
    seed: f32,
) {
    out.push(Instance {
        piece,
        transform: Mat4::from_scale_rotation_translation(size, Quat::from_rotation_y(yaw), p),
        color,
        course: [0.; 2],
        seed,
        motion: [0.; 4],
    });
}
struct Field<'a> {
    site: Site,
    spec: &'a Landscape,
    seed: u32,
    phase: f32,
    uplift: highlands::Uplift,
    sea: f32,
}
impl<'a> Field<'a> {
    fn new(site: Site, spec: &'a Landscape, seed: u32) -> Self {
        let seed = spec.seed.unwrap_or(seed);
        let deck = site.corridor.map_or(0., |[_, _, y]| y);
        Self {
            site,
            spec,
            seed,
            uplift: highlands::Uplift::new(&spec.highlands, seed),
            phase: noise(seed ^ 581) * std::f32::consts::TAU,
            sea: (-site.drop + spec.water).min(deck - 0.27),
        }
    }
    /// Settled reaches retain a gentle, level walk along each bank.
    fn river(&self, x: f32) -> (f32, f32) {
        let bend =
            3.35 * (x * 0.053 + self.phase).sin() + 0.96 * (x * 0.123 + self.phase * 2.).sin();
        let width = self.spec.river * (1. + 0.119 * (x * 0.084 - self.phase).sin());
        let center = self.site.center.y - self.site.half.y - 10.8 - self.spec.river + bend;
        let (mid, width) = foreshore::channel(self, x, center, width);
        // The channel widens into long meanders outside the quays. Water
        // still follows the same submerged triangles through the last bend.
        let plain = fade(110., 385., x.abs());
        let bend = (x * 0.016 + self.phase).sin() + 0.26 * (x * 0.034 - self.phase).cos();
        (mid + 46. * bend * plain, width * (1. + 0.82 * plain))
    }
    /// Signed distance in metres inland from the quay.
    fn bank(&self, p: Vec2) -> f32 {
        Self::setback(p.y, self.river(p.x))
    }
    fn setback(z: f32, (mid, w): (f32, f32)) -> f32 {
        if w > 0. { (z - mid).abs() - w } else { 200. }
    }
    fn town(&self, p: Vec2) -> f32 {
        self.spec.fields.town_at(p, self.spec.town)
    }
    fn forest(&self, p: Vec2) -> f32 {
        self.spec.fields.forest_at(p, self.spec.forest)
    }
    fn vertex(&self, p: Vec2, y: f32, bank: f32) -> Vertex {
        let shore =
            if self.spec.river >= 2. && self.spec.town == 0. && self.spec.fields.town.is_empty() {
                (y - self.sea) * 2.7
            } else {
                blend(bank.max(8.), bank, fade(0.025, 0.13, self.town(p)))
            };
        Vertex {
            position: [p.x, y, p.y],
            normal: [0., 1., 0.],
            uv: [shore, 0.],
        }
    }
    fn height(&self, p: Vec2, bank: f32) -> f32 {
        let d = self.site.distance(p);
        // Low and gently occupied ground around the town, long ranges
        // beyond it. Cut a level terrace into developed banks. Local
        // edits are layered on last so they may still move the water.
        let town = self.town(p);
        let terrace = fade(0., 0.36, town);
        let inland = fade(1.5 + 8. * terrace, 33. + 4. * terrace, bank);
        let h = &self.spec.highlands;
        let hill = if inland > 0. && self.spec.relief > 0. {
            self.uplift.natural(h, p, d, town) * self.spec.relief
        } else {
            0.
        };
        let mut y = 1.18 + inland * hill;
        // Long folds rise behind the foothills. The river and the rail pass
        // cut through them as well. A flat map must stay flat at every LOD.
        let reach = p.length();
        if reach > 96. && self.spec.relief > 0. {
            // Behind the last crest the ground falls back to the plain, so
            // the rim of the mesh never shows against the far ranges.
            let ascent = fade(96., 416., reach)
                * fade(0., 104., bank.min(d))
                * (1. - fade(520., 672., p.abs().max_element()));
            let summit = self.uplift.drained(h, p) * self.spec.relief.sqrt();
            y += ascent * (summit - 0.75 * inland * hill);
        }
        if bank < 1.05 {
            let low = value(p * 0.038, self.seed);
            let wide = value(p * 0.013, self.seed ^ 23471);
            let ridge = 1. - (2. * wide - 1.).abs();
            let grit = value(p * 0.15, self.seed ^ 1437) - 0.5;
            // On a natural bank the underwater shelf extends several
            // metres into the channel. Retaining walls have a sharp toe.
            let shelf = self.spec.river.min(10.) * (0.43 + 0.25 * wide);
            let outer = shelf.max(1.65);
            let bed = -2.85 + low + (1. - terrace) * (grit * 0.85 + 0.41 * (ridge - 0.5));
            let shoal = blend(bed, -0.23, fade(-outer, -0.43, bank));
            let beach = blend(shoal, 1.18, fade(-0.87, 1.05, bank));
            y = blend(beach, blend(bed, 1.18, fade(-1.65, 1.05, bank)), terrace);
        }
        y = foreshore::shelf(self, p, bank, y);
        for range in &h.ranges {
            y += range.at(p, h.ruggedness);
        }
        y += self.spec.fields.rise_at(p);
        for b in &self.spec.brushes {
            let t = p.distance_squared(vec2(b.x, b.z)) / (b.radius * b.radius);
            if t < 1. {
                y += b.rise * (1. - t) * (1. - t);
            }
        }
        y = (y - self.site.drop).clamp(-58., 55. + 182. * fade(RANGE, 365., p.abs().max_element()));
        // Keep terrain out of the playable envelope even under extreme edits.
        let margin = ((p - self.site.center).abs() - self.site.half).max_element();
        let mut cap = -0.31 + fade(1.2, 12., margin) * 60. + 182. * fade(120., 265., margin);
        if let Some([x, width, level]) = self.site.corridor {
            cap = cap.min(
                level - 0.22
                    + 60. * fade(1.1, 10., (x - p.x).abs() - width)
                    + 182. * fade(82., 212., (x - p.x).abs() - width),
            );
        }
        y.min(cap)
    }
}

static AXIS: std::sync::LazyLock<[f32; N]> = std::sync::LazyLock::new(|| {
    std::array::from_fn(|i| {
        let t = (i as f32 - HALF as f32) / HALF as f32;
        t * (78. + (RANGE - 78.) * t * t * t * t)
    })
});

fn index(x: f32) -> usize {
    AXIS.partition_point(|&v| v <= x).clamp(1, N - 1) - 1
}
/// Interpolate on the emitted triangles, including which way the quad
/// splits. Sampling the continuous noise again leaves thin air at a trunk.
fn sample_height(vertices: &[Vertex], p: Vec2) -> f32 {
    let i = index(p.x);
    let j = index(p.y);
    let t = |v: f32, k: usize| ((v - AXIS[k]) / (AXIS[k + 1] - AXIS[k])).clamp(0., 1.);
    let x = t(p.x, i);
    let z = t(p.y, j);
    let a = j * N + i;
    let y = |k: usize| vertices[k].position[1];
    y(a) * (1. - x.max(z))
        + y(a + N + 1) * x.min(z)
        + if x > z {
            y(a + 1) * (x - z)
        } else {
            y(a + N) * (z - x)
        }
}

struct Grid {
    part: Part,
    lighting: Vec<(Vec2, f32, f32)>,
    parcels: Vec<Parcel>,
    invalid: Option<&'static str>,
}
impl Grid {
    // Grid and panorama use the same winding. Indexed collection keeps
    // each vertex in row-major order, even when separate rows are sampled
    // on different workers. Standalone scenery builds remain serial.
    fn watershed<const SIDE: usize>(sample: impl Fn(usize, usize) -> Vertex + Sync) -> Part {
        let mut part = surface("watershed");
        let vertex = |k: usize| sample(k % SIDE, k / SIDE);
        #[cfg(feature = "rayon")]
        {
            use rayon::prelude::*;
            part.vertices = (0..SIDE * SIDE)
                .into_par_iter()
                .with_min_len(SIDE * 2)
                .map(vertex)
                .collect();
        }
        #[cfg(not(feature = "rayon"))]
        {
            part.vertices = (0..SIDE * SIDE).map(vertex).collect();
        }
        part.indices.reserve(6 * (SIDE - 1) * (SIDE - 1));
        for j in 1..SIDE {
            for i in 1..SIDE {
                let e = (j * SIDE + i) as u32;
                let a = e - SIDE as u32 - 1;
                part.indices.extend_from_slice(&[a, e - 1, e, a, e, a + 1]);
            }
        }
        part
    }

    fn build(f: &Field) -> Self {
        // Shared vertices out to the fog line, denser at play distance.
        let axis = &*AXIS;
        let course = axis.map(|x| f.river(x));
        let mut part = Self::watershed::<N>(|i, j| {
            let (x, z) = (axis[i], axis[j]);
            let p = vec2(x, z);
            let bank = Field::setback(z, course[i]);
            let mut y = f.height(p, bank);
            // The nonuniform grid gets coarser near the boundary. A
            // triangle can cross a narrow rail even with all vertices
            // outside it. Constrain every corner of any touching cell.
            let left = axis[i.saturating_sub(1)];
            let right = axis[(i + 1).min(N - 1)];
            let front = axis[j.saturating_sub(1)];
            let back = axis[(j + 1).min(N - 1)];
            let lo = f.site.center - f.site.half;
            let hi = f.site.center + f.site.half;
            if right >= lo.x && left <= hi.x && front <= hi.y && back >= lo.y {
                y = y.min(-0.31);
            }
            if let Some([x, w, bed]) = f.site.corridor
                && left <= x + w
                && right >= x - w
            {
                y = y.min(bed - 0.22);
            }
            f.vertex(p, y, bank)
        });
        for j in 0..N {
            for i in 0..N {
                let at = |x: usize, y: usize| Vec3::from_array(part.vertices[y * N + x].position);
                let dz = at(i, (j + 1).min(N - 1)) - at(i, j.saturating_sub(1));
                let dx = at((i + 1).min(N - 1), j) - at(i.saturating_sub(1), j);
                part.vertices[j * N + i].normal = dz.cross(dx).normalize().into();
            }
        }
        Self {
            part,
            lighting: Vec::new(),
            parcels: Vec::new(),
            invalid: None,
        }
    }
    fn sample(&self, p: Vec2) -> f32 {
        sample_height(&self.part.vertices, p)
    }
    fn rectangle(&self, p: Vec2, half: Vec2) -> [usize; 4] {
        [
            index(p.x - half.x),
            index(p.x + half.x) + 1,
            index(p.y - half.y),
            index(p.y + half.y) + 1,
        ]
    }
    fn span(&self, p: Vec2, half: Vec2) -> (f32, f32) {
        let [l, r, t, b] = self.rectangle(p, half);
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        for j in t..=b {
            for i in l..=r {
                let y = self.part.vertices[j * N + i].position[1];
                lo = lo.min(y);
                hi = hi.max(y);
            }
        }
        (lo, hi)
    }
    /// Set a lot in the same stone as the quay. Its distance from the water
    /// stays past the 6.4 m that reads as an open promenade.
    fn pave(&mut self, lot: &settlement::Lot) {
        let [l, r, t, b] = self.rectangle(lot.center, lot.half + 2.4);
        for j in t..=b {
            for v in &mut self.part.vertices[j * N + l..=j * N + r] {
                v.uv[0] = v.uv[0].min(PAVED);
            }
        }
    }
    fn paved(&self, p: Vec2) -> bool {
        self.part.vertices[index(p.y) * N + index(p.x)].uv[0] <= PAVED
    }
    fn light(&mut self, p: Vec2, r: f32, energy: f32) {
        self.lighting.push((p, r, energy));
    }
    fn bake(&mut self, p: Vec2, radius: f32, amp: f32) {
        let [l, r, t, b] = self.rectangle(p, Vec2::splat(radius));
        for j in t..=b {
            for i in l..=r {
                let v = &mut self.part.vertices[j * N + i];
                let r = vec2(v.position[0], v.position[2]).distance_squared(p) / (radius * radius);
                if r < 1. {
                    v.uv[1] += amp * (1. - r) * (1. - r) / (1. + 6. * r);
                }
            }
        }
    }
    fn finish(self, sea: f32) -> (Asset, Asset) {
        let mut water = surface("river");
        let mut indices = vec![u32::MAX; self.part.vertices.len()];
        for tri in self.part.indices.as_chunks::<3>().0 {
            if tri
                .iter()
                .all(|&k| self.part.vertices[k as usize].position[1] >= sea)
            {
                continue;
            }
            for &idx in tri {
                let i = idx as usize;
                if indices[i] == u32::MAX {
                    let v = self.part.vertices[i];
                    let [x, y, z] = v.position;
                    indices[i] = water.vertices.len() as u32;
                    water.vertices.push(Vertex {
                        position: [x, sea, z],
                        normal: [0., 1., 0.],
                        uv: [sea - y, v.uv[1]],
                    });
                }
                water.indices.push(indices[i]);
            }
        }
        let mut lake = Asset::default();
        if !water.indices.is_empty() {
            lake.parts.push(water)
        }
        (
            Asset {
                parts: vec![self.part],
                ..Default::default()
            },
            lake,
        )
    }
}
pub use trees::{far_pine, pine};
pub fn generate(seed: u32, site: Site, spec: &Landscape) -> Result<Vista, &'static str> {
    site.validate()?;
    spec.check_fields()?;
    let mut assemblies = landmarks::prepare(spec, Some(site))?;
    let field = Field::new(site, spec, seed);
    let mut grid = Grid::build(&field);
    let mut instances = Vec::new();
    let reserved = landmarks::seat(&mut assemblies, &field, &mut grid, &mut instances);
    let start = instances.len();
    foundation::build(&field, &mut grid, &mut instances);
    let foundations = start..instances.len();
    let lots = settlement::build(&field, &mut grid, &mut instances, reserved);
    understory::scatter(&field, &mut grid, &lots, &mut instances);
    trees::grove(&field, &mut grid, &lots, &mut instances);
    foreshore::scatter(&field, &mut grid, &lots, &mut instances);
    if let Some(issue) = grid.invalid {
        return Err(issue);
    }
    let parcels = std::mem::take(&mut grid.parcels);
    for (p, r, l) in std::mem::take(&mut grid.lighting) {
        grid.bake(p, r, l);
    }
    let (land, water) = grid.finish(field.sea);
    Ok(Vista {
        site: Some(site),
        seed: field.seed,
        foundations,
        picking: Default::default(),
        traversal: Default::default(),
        stream: Default::default(),
        lanterns: Default::default(),
        flow_rate: spec.current,
        wave_scale: spec.waves,
        parcels,
        land,
        water,
        instances,
        assemblies,
    })
}
