//! A motion is a named body (a recipe or fresh geometry), local joints, a
//! route, and a clock. Only data crosses the Architect boundary. The same
//! matrices drive instancing, standing, contact, attention and pointing.
mod aisle;
mod clearance;
mod contact;
mod hyperwire;
pub(crate) mod intent;
mod linkage;
mod motion;
#[cfg(test)]
mod rolling;
pub mod sight;
mod train;

use crate::{
    game::Game,
    geometry::{Batch, mesh_id},
    hotel::Hotel,
    railpath::{Path, Travel},
    vigilance::Impact,
};
use anyhow::{Result, bail, ensure};
use dream_scenery::{
    Asset, Detail,
    design::{
        Design, Piece,
        fill::{Fill, Flow},
    },
    vista::{Site, Vista},
};
use glam::{Mat4, Quat, Vec2, Vec3, Vec3Swizzles, vec3};
use serde::{Deserialize, Serialize};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
enum Body {
    Kit(String),
    Built(Vec<Piece>),
    Wire(hyperwire::Hyperwire),
}

// An untagged derive discards the actual failure of each alternative.
// Dispatch on the JSON shape so a repair sees the missing field, invalid
// material or bad co-ordinate on the first attempt.
impl<'de> Deserialize<'de> for Body {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::{self, value::MapAccessDeserializer};
        struct Parts;
        impl<'de> de::Visitor<'de> for Parts {
            type Value = Body;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a kit name, an array of parts, or a projected wire")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Body, E> {
                Ok(Body::Kit(v.into()))
            }
            fn visit_map<A: de::MapAccess<'de>>(self, v: A) -> Result<Body, A::Error> {
                hyperwire::Hyperwire::deserialize(MapAccessDeserializer::new(v)).map(Body::Wire)
            }
            fn visit_seq<A: de::SeqAccess<'de>>(self, mut v: A) -> Result<Body, A::Error> {
                let mut parts = Vec::new();
                while let Some(piece) = v.next_element::<Piece>().map_err(|e| {
                    de::Error::custom(format!("Moving part {}: {e}", parts.len() + 1))
                })? {
                    parts.push(piece);
                }
                Ok(Body::Built(parts))
            }
        }
        d.deserialize_any(Parts)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Guide {
    Street,
    Bridge,
    Aisle,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
enum Route {
    Guide(Guide),
    Points(Vec<[f32; 3]>),
}

fn yes() -> bool {
    true
}
fn unit() -> f32 {
    1.
}
fn up() -> [f32; 3] {
    [0., 1., 0.]
}
fn one() -> u8 {
    1
}
fn pace() -> f32 {
    2.4
}

fn is_zero(v: &f32) -> bool {
    *v == 0.
}

// An omitted flag can inherit a default. Explicit null is not a boolean.
fn flag<'de, D: serde::Deserializer<'de>>(value: D) -> Result<Option<bool>, D::Error> {
    bool::deserialize(value).map(Some)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Joint {
    parts: Vec<Piece>,
    /// An earlier joint of this assembly that carries this one. Pivots, axes
    /// and slides all stay in the shared rest frame of the body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent: Option<usize>,
    #[serde(default)]
    mounted: bool,
    /// Socket geometry is authored relative to the hinge, including radial
    /// repeats. Ordinary joints use the body frame, even with non-zero pivots.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    local: bool,
    /// Part of the shared stroke in which this joint moves. The same pose
    /// on the way back recovers the same geometry in reverse order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    during: Option<[f32; 2]>,
    /// Positive rest scale around the socket. Keep transforms invertible
    /// for contact, attachment and ray queries even when folded shut.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stowed: Option<f32>,
    #[serde(default)]
    pivot: [f32; 3],
    #[serde(default = "up")]
    axis: [f32; 3],
    #[serde(default)]
    spin: f32,
    /// Rolling radius in the same unscaled metres as the pivot and parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    roll: Option<f32>,
    #[serde(default)]
    swing: f32,
    #[serde(default)]
    slide: [f32; 3],
    #[serde(default = "unit")]
    frequency: f32,
    #[serde(default)]
    phase: f32,
    #[serde(default)]
    flex: f32,
    #[serde(default)]
    pulse: f32,
    // On a body made wholly of a rigid support joint, distinguish omitted
    // solidity from a deliberate opt-out. Appendages stay non-solid by default.
    #[serde(
        default,
        deserialize_with = "flag",
        skip_serializing_if = "Option::is_none"
    )]
    solid: Option<bool>,
}

impl Joint {
    /// Convert part coordinates to the rest frame used by both the mesh
    /// and the sightline solver. A world-space joint already includes this.
    fn rest_offset(&self) -> Vec3 {
        if self.local {
            Vec3::from(self.pivot)
        } else {
            Vec3::ZERO
        }
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.during.is_some_and(|[a, b]| {
            !(0.0..=1.0).contains(&a) || !(0.0..=1.0).contains(&b) || (a - b).abs() < 0.01
        }) || self.stowed.is_some_and(|k| !(0.02..=1.).contains(&k))
        {
            return Err("Use during:[start,end] inside 0–1, at least .01 apart, and stowed:.02–1.");
        }
        if !(0.0..=2.0).contains(&self.flex)
            || self.flex > 0. && self.solid == Some(true)
            || self.pulse.abs() > 0.8
        {
            return Err(
                "Flex 0–2 m requires a nonsolid joint. Pulse is a scale variation from −0.8 to 0.8.",
            );
        }
        if let Some(r) = self.roll
            && (!(0.04..=4.).contains(&r)
                || self.spin != 0.
                || self.swing != 0.
                || self.pulse != 0.
                || self.flex != 0.)
        {
            return Err("Use roll .04–4 m on a rigid joint without spin, swing, pulse or flex.");
        }
        if !self.pivot.iter().all(|a| a.abs() <= 8.)
            || !self.slide.iter().all(|a| a.abs() <= 8.)
            || !self.axis.iter().all(|a| a.abs() <= 1024.)
            || Vec3::from(self.axis).length() < 1e-4
            || self.spin.abs() > 1440.
            || self.swing.abs() > 360.
            || self.phase.abs() > 3600.
            || !(0.0..=8.).contains(&self.frequency)
            || self.parts.is_empty()
        {
            return Err(
                "A joint needs parts, a nonzero axis, pivot/slide ±8m, spin ±1440°/s, swing ±360°, phase ±3600° and frequency 0–8Hz.",
            );
        }
        Ok(())
    }
    /// This joint's own share of the common stroke.
    fn eased(&self, wave: f32) -> f32 {
        if let Some([start, end]) = self.during {
            let u = ((wave - start) / (end - start)).clamp(0., 1.);
            u * u * (3. - 2. * u)
        } else {
            wave
        }
    }
    /// Transform for an already-eased `wave`, rotation `angle` (radians) and unit `axis`.
    #[inline]
    fn transform(&self, wave: f32, angle: f32, axis: Vec3) -> Mat4 {
        let pivot = Vec3::from(self.pivot);
        let q = if angle == 0. {
            Quat::IDENTITY
        } else {
            Quat::from_axis_angle(axis, angle)
        };
        let scale = self
            .stowed
            .map_or(1. + self.pulse * wave, |rest| {
                rest + (1. + self.pulse - rest) * wave.max(0.)
            })
            .max(0.02);
        Mat4::from_scale_rotation_translation(
            Vec3::splat(scale),
            q,
            pivot - q * pivot * scale + Vec3::from(self.slide) * wave,
        )
    }
    /// Motion for an already-eased servo stroke wave (non-rolling, non-spinning).
    #[inline]
    fn stroke_matrix(&self, wave: f32, axis: Vec3) -> Mat4 {
        self.transform(wave, (self.swing * wave).to_radians(), axis)
    }
    /// Motion relative to the parent joint, or to the body without one.
    fn matrix(&self, t: f32, rolled: f64, pose: Option<f32>) -> Mat4 {
        let wave = self.eased(pose.unwrap_or_else(|| {
            (std::f32::consts::TAU * self.frequency * t + self.phase.to_radians()).sin()
        }));
        let angle = match self.roll {
            Some(r) => (rolled / f64::from(r) % std::f64::consts::TAU) as f32,
            None => (self.spin * t + self.swing * wave).to_radians(),
        };
        let axis = if angle == 0. {
            Vec3::Y
        } else {
            Vec3::from(self.axis).normalize()
        };
        self.transform(wave, angle, axis)
    }
}

thread_local! {
    static STRIP_SPEC_GEOMETRY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn with_stripped_geometry<T>(f: impl FnOnce() -> T) -> T {
    struct Guard(bool);
    impl Drop for Guard {
        fn drop(&mut self) {
            STRIP_SPEC_GEOMETRY.with(|c| c.set(self.0));
        }
    }
    let prev = STRIP_SPEC_GEOMETRY.with(|c| c.replace(true));
    let _guard = Guard(prev);
    f()
}

fn serialize_body<S: serde::Serializer>(
    body: &Body,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    if STRIP_SPEC_GEOMETRY.with(std::cell::Cell::get) {
        serializer.serialize_none()
    } else {
        body.serialize(serializer)
    }
}

fn serialize_joints<S: serde::Serializer>(
    joints: &[Joint],
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    if STRIP_SPEC_GEOMETRY.with(std::cell::Cell::get) {
        serializer.serialize_none()
    } else {
        joints.serialize(serializer)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub name: String,
    #[serde(serialize_with = "serialize_body")]
    body: Body,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        serialize_with = "serialize_joints"
    )]
    joints: Vec<Joint>,
    route: Route,
    #[serde(default = "pace")]
    speed: f32,
    #[serde(default = "unit")]
    rate: f32,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    seconds: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pose: Option<f32>,
    #[serde(default, rename = "poseFrom", skip_serializing_if = "Option::is_none")]
    pose_from: Option<f32>,
    // A newly authored first stroke may be numerically identical to a
    // settled one. An edge distinguishes rebuilding from retiming it.
    #[serde(
        default,
        rename = "poseEdge",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pose_edge: bool,
    #[serde(default, rename = "poseSeconds", skip_serializing_if = "is_zero")]
    pose_seconds: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mount: Option<usize>,
    #[serde(default)]
    travel: Travel,
    #[serde(default = "yes")]
    ground: bool,
    // None preserves authored point routes. Room placement records true
    // for floor contact on playback. An explicit false pins the request.
    #[serde(
        default,
        deserialize_with = "flag",
        skip_serializing_if = "Option::is_none"
    )]
    fit: Option<bool>,
    #[serde(default = "yes")]
    smooth: bool,
    #[serde(default = "yes")]
    face: bool,
    #[serde(default = "yes")]
    solid: bool,
    #[serde(default)]
    rails: bool,
    #[serde(default = "one")]
    count: u8,
    #[serde(default)]
    spacing: Option<f32>,
    #[serde(default)]
    start: Option<f32>,
    #[serde(default)]
    delay: f32,
    #[serde(default = "unit")]
    scale: f32,
    #[serde(default)]
    lift: f32,
    #[serde(default)]
    yaw: f32,
    #[serde(default)]
    spin: f32,
    #[serde(default)]
    bob: f32,
    #[serde(default = "unit")]
    frequency: f32,
    #[serde(default)]
    seed: Option<u32>,
}

pub(crate) const MOTION_BYTES: usize = 384 * 1024;

pub fn validate(specs: &[Spec]) -> Result<(), &'static str> {
    if specs.len() > 8 || specs.iter().map(|s| s.count as usize).sum::<usize>() > 24 {
        return Err("Keep at most 8 motions and 24 moving copies in this layer.");
    }
    let mut aggregate = 0;
    for (i, s) in specs.iter().enumerate() {
        let mut parts = 0;
        if !(1..=36).contains(&s.name.len())
            || s.name.trim() != s.name
            || s.name.contains(char::is_control)
            || specs[..i]
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&s.name))
        {
            return Err("Each motion needs a distinct name of 1–36 bytes.");
        }
        if !(0.0..=30.).contains(&s.seconds) {
            return Err("Use 0–30 dream seconds to change lift.");
        }
        if !(0.0..=30.).contains(&s.pose_seconds) {
            return Err("Use 0–30 dream seconds for a servo stroke.");
        }
        if s.joints.iter().any(|j| {
            (j.during.is_some() || j.stowed.is_some()) && (s.pose.is_none() || j.roll.is_some())
        }) {
            return Err("Use during or stowed on a nonrolling joint with pose:0 in animate.");
        }
        if let Some(pose) = s.pose {
            if !(0.0..=1.0).contains(&pose) {
                return Err("Use a pose fraction from 0 to 1.");
            }
            if !s.pinned || s.joints.is_empty() {
                return Err(
                    "Use pose and servo on a pinned single-point motion with at least one joint.",
                );
            }
        } else if s.pose_seconds != 0. {
            return Err("Use poseSeconds only with pose or servo.");
        } else if s.pose_from.is_some() {
            return Err("Use poseFrom only with pose or servo.");
        }
        if let Some(from) = s.pose_from
            && !(0.0..=1.0).contains(&from)
        {
            return Err("Use a pose fraction from 0 to 1.");
        }
        if !(0.0..=8.).contains(&s.rate) {
            return Err("Use a motion rate 0 to 8 (0 holds the current pose).");
        }
        if s.speed.abs() > 75.
            || !(0.025..=14.).contains(&s.scale)
            || s.yaw.abs() > 3600.
            || s.spin.abs() > 720.
            || s.bob.abs() > 16.
            || !(0.0..=8.).contains(&s.frequency)
            || s.lift.abs() > 128.
            || !(0.0..=600.).contains(&s.delay)
            || s.count == 0
            || s.spacing.is_some_and(|d| !(0.02..=200.).contains(&d))
            || s.start.is_some_and(|d| d.abs() > 8192.)
        {
            return Err(
                "Motion limits: speed ±75m/s, scale .025–14, lift ±128m, spin ±720°/s, bob ±16m at 0–8Hz, delay 0–600s, spacing .02–200m, start ±8192m.",
            );
        }
        if s.joints.len() > 16 {
            return Err("Use at most 16 joints per assembly.");
        }
        for j in &s.joints {
            j.validate()?;
            parts += j.parts.len();
        }
        linkage::validate(&s.joints)?;
        match &s.body {
            Body::Kit(k)
                if !dream_scenery::KINDS.contains(&k.as_str())
                    || matches!(k.as_str(), "greenhouse" | "concourse") =>
            {
                return Err(
                    "Unknown vehicle. Supply your own array of shapes in place of the kind string.",
                );
            }
            Body::Wire(wire) => {
                wire.validate()?;
                if !s.joints.is_empty() || s.solid {
                    return Err(
                        "A projected wire is light. Set solid:false and use rotation planes in place of joints.",
                    );
                }
                parts += wire.edge_count();
            }
            Body::Built(p) => {
                parts += p.len();
                if p.is_empty() && s.joints.is_empty() {
                    return Err("Animate needs some geometry.");
                }
            }
            _ => {}
        }
        if parts > 256 {
            return Err("Use at most 256 design parts in one moving assembly.");
        }
        aggregate += parts;
        if let Route::Points(p) = &s.route {
            if !(2..=64).contains(&p.len())
                || p.iter().flatten().any(|c| !(-256.0..=256.).contains(c))
            {
                return Err("Use 2–64 route points in metres, within ±256m.");
            }
            if Path::new(p, s.travel, s.smooth).is_err() {
                return Err(
                    "Use distinct consecutive points. A loop needs at least three positions.",
                );
            }
        } else if s.travel == Travel::Loop {
            return Err(
                "Use shuttle for a return along one road, or make a loop from three or more points.",
            );
        }
    }
    // Vertex grids can use far more data per part than small primitives.
    // Bound saved/loaded worlds as well as fresh scripts. Reserve space in
    // the rules VM for other scenery and for editing an existing design.
    if aggregate > 0 {
        struct Count(usize);
        impl std::io::Write for Count {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0 += buf.len();
                if self.0 > MOTION_BYTES {
                    return Err(std::io::Error::other("exceeded"));
                }
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut counter = Count(0);
        if serde_json::to_writer(&mut counter, specs).is_err() || counter.0 > MOTION_BYTES {
            return Err("The moving designs exceed 384 KiB. Use fewer curve or grid samples.");
        }
    }
    if aggregate > 768 {
        return Err(
            "Use at most 768 design parts across all moving assemblies. Erase or simplify a motion first.",
        );
    }
    Ok(())
}

impl Spec {
    pub(crate) fn has_joints(&self) -> bool {
        !self.joints.is_empty()
    }

    pub(crate) fn body_json(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(&self.body)
    }

    pub(crate) fn joints_json(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(&self.joints)
    }

    pub(crate) fn copy_body_from(&mut self, other: &Self) {
        self.body = other.body.clone();
    }

    pub(crate) fn copy_joints_from(&mut self, other: &Self) {
        self.joints = other.joints.clone();
    }

    pub(crate) fn validate_mount(&self, props: &[crate::data::Prop]) -> Result<()> {
        if let Some(slot) = self.mount {
            ensure!(
                self.pinned
                    && self.speed == 0.
                    && matches!(&self.route,Route::Points(v) if v.len()==2)
                    && props
                        .get(slot)
                        .is_some_and(|p| p.asset == "custom" && p.loose.is_none()),
                "Mount {} on a stationary craft.",
                self.name
            );
        }
        Ok(())
    }

    pub(crate) fn remap_mount(&mut self, slots: &[usize]) {
        if let Some(slot) = &mut self.mount {
            // validate_mount checked this index before the reorder.
            *slot = slots[*slot];
        }
    }

    /// Move a pinned system with its support, preserving the synthetic
    /// 2 cm reference point, stroke phase and the scale of the object.
    pub(crate) fn carry_mount(&mut self, slot: Option<usize>, matrix: glam::Mat4, turn: f32) {
        if self.mount == slot
            && let Route::Points(points) = &mut self.route
            && let [first, second] = &mut points[..]
        {
            let p = matrix.transform_point3(glam::Vec3::from(*first));
            *first = p.to_array();
            *second = (p + glam::Vec3::Z * 0.02).to_array();
            self.yaw = (self.yaw + turn) % 360.;
        }
    }

    pub(crate) fn shift_mount(&mut self, slot: usize, delta: glam::Vec3) {
        if self.mount == Some(slot)
            && let Route::Points(points) = &mut self.route
        {
            for p in points {
                *p = (glam::Vec3::from(*p) + delta).to_array();
            }
        }
    }
}

// A named installation can be replaced in the same edit. Indices alone
// cannot say whether a cue still belongs to it. Preserve retiming, turning
// or relocating a sculpture, but a new set of moving pieces is a new puzzle.
pub(crate) fn replaced(name: &str, old: &[Spec], next: &[Spec]) -> bool {
    let named = |s: &&Spec| s.name.eq_ignore_ascii_case(name);
    match (old.iter().find(named), next.iter().find(named)) {
        (Some(a), Some(b)) => {
            a.body != b.body
                || a.joints.len() != b.joints.len()
                || a.joints
                    .iter()
                    .zip(&b.joints)
                    .any(|(a, b)| a.parts != b.parts || a.rest_offset() != b.rest_offset())
        }
        (Some(_), None) => true,
        _ => false,
    }
}

pub fn receipt(before: &[Spec], after: &[Spec]) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    for m in after.iter().filter(|s| !before.contains(s)) {
        let route = match &m.route {
            Route::Guide(Guide::Street) => "street",
            Route::Guide(Guide::Bridge) => "bridge",
            Route::Guide(Guide::Aisle) => "aisle",
            _ => "path",
        };
        let _ = write!(
            s,
            " {} · {} × {} · {:.2} m/s · {} joints.",
            m.name,
            m.count,
            route,
            m.speed,
            m.joints.len()
        );
    }
    for old in before
        .iter()
        .filter(|s| !after.iter().any(|m| m.name == s.name))
    {
        let _ = write!(s, " Removed {}.", old.name);
    }
    s
}

struct Mesh {
    id: u64,
    model: Rc<Asset>,
    joint: Option<usize>,
    solid: bool,
    center: Vec3,
    half: Vec3,
    radius: f32,
}
struct Assembly {
    gear: Option<train::Gear>,
    meshes: Vec<Mesh>,
    /// Loose contents and the mesh whose frame carries their vessel. They
    /// only draw. Contact and sight already stop at the vessel.
    fills: Vec<(usize, Fill)>,
    fill_sig: u64,
    distant: bool,
    extent: Vec3,
    tris: usize,
    boxes: usize,
    swept: std::cell::RefCell<Option<aisle::SweptCache>>,
}

impl Assembly {
    fn build(s: &Spec, seed: u32, detail: Detail) -> Result<Self> {
        if let Body::Wire(wire) = &s.body {
            return Ok(Self {
                gear: None,
                meshes: vec![],
                fills: vec![],
                fill_sig: 0,
                distant: detail == Detail::Far,
                extent: wire.validate().map_err(anyhow::Error::msg)?,
                // Three capped cylinders and up to two vertex jewels per edge.
                tris: wire.edge_count() * (3 * 120 + 2 * 80),
                boxes: 0,
                swept: std::cell::RefCell::new(None),
            });
        }
        let mut meshes = vec![];
        let train = matches!(&s.body, Body::Kit(name) if name == "train");
        let (car, gear) = if train {
            let [car, bogie, wheels] =
                dream_scenery::line::articulated(s.seed.unwrap_or(seed), detail);
            (Some(car), Some(train::Gear::new(bogie, wheels, detail)))
        } else {
            (None, None)
        };
        let mut extent = Vec3::ZERO;
        let mut tris = gear.as_ref().map_or(0, train::Gear::triangles);
        let mut boxes = 0;
        let mut add = |mesh: Asset, joint: Option<usize>, solid: bool| -> Result<()> {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = -lo;
            for v in mesh.parts.iter().flat_map(|p| &p.vertices) {
                let p = Vec3::from(v.position);
                ensure!(p.is_finite(), "A moving part has no finite bounds.");
                lo = lo.min(p);
                hi = hi.max(p);
            }
            if train && joint.is_none() {
                // Include the wheel flanges in swept bounds, focus and shadows.
                lo.y = 0.;
            }
            ensure!(lo.is_finite() && hi.is_finite(), "Empty motion mesh.");
            extent = extent.max(lo.abs().max(hi.abs()));
            tris += mesh.triangles();
            ensure!(
                tris <= 245_000,
                "Simplify {} to under 245k triangles.",
                s.name
            );
            let mut mesh = mesh;
            if solid && mesh.boxes.is_empty() {
                // Some kit ornaments were scenery-only. A solid copy still
                // gets a footprint derived from its actual render mesh.
                let c = (hi + lo) * 0.5;
                let e = hi - lo;
                mesh.boxes.push([c.x, c.y, c.z, e.x, e.y, e.z]);
            }
            if solid {
                boxes += mesh.boxes.len();
            }
            meshes.push(Mesh {
                id: mesh_id(),
                model: Rc::new(mesh),
                joint,
                solid,
                center: (lo + hi) * 0.5,
                half: (hi - lo) * 0.5,
                radius: hi.distance(lo) * 0.5,
            });
            Ok(())
        };
        let built = |parts: &[Piece]| {
            Design {
                name: s.name.clone(),
                parts: parts.to_vec(),
                suspended: true,
                keep_origin: true,
            }
            .articulated()
            .map_err(anyhow::Error::msg)
        };
        // Seat a hinge on whatever carries it, the body or another joint.
        let bearings = |parent: Option<usize>| {
            s.joints
                .iter()
                .filter(move |j| j.mounted && j.slide == [0.; 3] && j.parent == parent)
                .map(|j| dream_scenery::mount::Socket {
                    pivot: j.pivot,
                    axle: (j.spin != 0. || j.roll.is_some()).then_some(j.axis),
                })
        };
        let mut fills = Vec::new();
        let body = usize::from(!matches!(&s.body, Body::Built(parts) if parts.is_empty()));
        match &s.body {
            Body::Kit(kind) => add(
                car.or_else(|| dream_scenery::generate(kind, s.seed.unwrap_or(seed)))
                    .ok_or_else(|| {
                        anyhow::anyhow!("No kit called {kind}. Give animate an array of parts.")
                    })?,
                None,
                s.solid,
            )?,
            Body::Built(parts) if !parts.is_empty() => {
                let (rigid, loose) = Fill::split(parts).map_err(anyhow::Error::msg)?;
                fills.extend(loose.into_iter().map(|f| (0, f)));
                let mut body = built(&rigid)?;
                dream_scenery::mount::fit(&mut body, bearings(None));
                add(body, None, s.solid)?;
            }
            _ => {}
        }
        for (i, j) in s.joints.iter().enumerate() {
            let (rigid, loose) = Fill::split(&j.parts).map_err(anyhow::Error::msg)?;
            ensure!(
                loose.is_empty() || j.flex == 0.,
                "Keep a filled vessel on a rigid joint, without flex."
            );
            fills.extend(loose.into_iter().map(|mut f| {
                f.shift(j.rest_offset());
                (body + i, f)
            }));
            let mut mesh = built(&rigid)?;
            if j.local {
                // Resolve once, after instancing radial repeats. All subsequent
                // queries (including swept bounds and flex) use the body frame.
                let offset = j.rest_offset();
                for v in mesh.parts.iter_mut().flat_map(|p| &mut p.vertices) {
                    let p = Vec3::from(v.position) + offset;
                    ensure!(
                        p.abs().cmple(Vec3::new(5., 7., 5.)).all(),
                        "Socket in {} extends beyond the assembly. Check relative offsets.",
                        s.name
                    );
                    v.position = p.to_array();
                }
                for b in &mut mesh.boxes {
                    b[0] += offset.x;
                    b[1] += offset.y;
                    b[2] += offset.z;
                }
            }
            dream_scenery::mount::fit(&mut mesh, bearings(Some(i)));
            add(mesh, Some(i), s.solid && j.solid == Some(true))?;
        }
        let mut fill_hasher = std::collections::hash_map::DefaultHasher::new();
        for &(mesh_idx, ref fill) in &fills {
            use std::hash::Hash;
            let (lo, hi) = fill.bounds();
            ensure!(
                lo.is_finite() && hi.is_finite(),
                "A moving part has no finite bounds."
            );
            ensure!(
                lo.abs().max(hi.abs()).cmple(Vec3::new(5., 7., 5.)).all(),
                "Filled vessel in {} extends beyond the assembly. Check relative offsets.",
                s.name
            );
            extent = extent.max(lo.abs().max(hi.abs()));
            let m = &mut meshes[mesh_idx];
            let m_lo = (m.center - m.half).min(lo);
            let m_hi = (m.center + m.half).max(hi);
            m.center = (m_lo + m_hi) * 0.5;
            m.half = (m_hi - m_lo) * 0.5;
            m.radius = m_hi.distance(m_lo) * 0.5;
            mesh_idx.hash(&mut fill_hasher);
            fill.hash_state(&mut fill_hasher);
        }
        for m in &meshes {
            ensure!(
                m.joint.is_none_or(|i| {
                    let bend = Vec3::new(0.8, 0., 0.6) * s.joints[i].flex;
                    linkage::within_reach(&s.joints, i, m.center, m.half + bend)
                }),
                "Linked joints in {} can reach over 16 m from the body. Use fewer or shorter links, or less slide.",
                s.name
            );
        }
        let fill_sig = if fills.is_empty() {
            0
        } else {
            std::hash::Hasher::finish(&fill_hasher)
        };
        // Every pool is cut again as it moves, so keep them few.
        ensure!(
            fills.len() * s.count as usize <= 12,
            "Use at most 12 filled vessels in {}, counting copies.",
            s.name
        );
        tris += fills.len() * FILL_TRIANGLES;
        ensure!(
            tris <= 245_000,
            "Simplify {} to under 245k triangles.",
            s.name
        );
        Ok(Self {
            gear,
            meshes,
            fills,
            fill_sig,
            distant: detail == Detail::Far,
            extent,
            tris,
            boxes,
            swept: std::cell::RefCell::new(None),
        })
    }
}

#[derive(Clone, Copy)]
struct Frame {
    from: Mat4,
    to: Mat4,
}

#[derive(Clone, Copy, Debug)]
struct Lift {
    from: f32,
    elapsed: f32,
    seconds: f32,
}

#[derive(Clone, Debug)]
struct Stroke {
    from: f32,
    elapsed: f32,
    seconds: f32,
    /// Per-joint starting waves when blending from differently phased
    /// oscillating joints. Empty when all joints share `from`.
    joints: Vec<f32>,
}

#[derive(Clone, Debug)]
struct SavedPools {
    fill_sig: u64,
    fills_per_copy: usize,
    flows: Vec<Flow>,
}

#[derive(Clone, Debug)]
pub(crate) struct ActuatorPose {
    name: String,
    actuator: bool,
    pinned: bool,
    delay: f32,
    lift: f32,
    slide: Option<Lift>,
    pose: Option<f32>,
    pose_seconds: f32,
    stroke: Option<Stroke>,
    distance: f64,
    kick: f64,
    rolled: f64,
    arrived: bool,
    pending_arrival: bool,
    age: f64,
    pools: Option<SavedPools>,
}

#[derive(Clone)]
struct ParkedPose {
    parent: std::sync::Arc<()>,
    name: String,
    delay: f32,
    lift: f32,
    slide: Option<Lift>,
    pose: Option<f32>,
    pose_seconds: f32,
    stroke: Option<Stroke>,
    rolled: f64,
    arrived: bool,
    pending_arrival: bool,
    age: f64,
    pools: Option<SavedPools>,
}

/// A full budget for one pool. Its real mesh changes with the attitude.
const FILL_TRIANGLES: usize = dream_scenery::design::fill::MAX_TRIANGLES;

/// The contents of one vessel on one copy. Meshes are cut lazily on draw so
/// multi-tick simulation steps never allocate discarded buffers. A new cut
/// takes a new mesh ID, retiring old buffers with any finished mover.
#[derive(Clone)]
struct Pool {
    flow: Flow,
    cache: std::cell::RefCell<Option<(u64, Rc<Asset>, bool)>>,
}

impl Pool {
    fn new(flow: Flow) -> Self {
        Self {
            flow,
            cache: std::cell::RefCell::new(None),
        }
    }

    fn invalidate(&mut self) {
        *self.cache.get_mut() = None;
    }

    fn draw(&self, fill: &Fill, distant: bool) -> (u64, Rc<Asset>) {
        let mut cache = self.cache.borrow_mut();
        if let Some((id, mesh, far)) = cache.as_ref()
            && *far == distant
        {
            return (*id, mesh.clone());
        }
        let built = (mesh_id(), Rc::new(fill.mesh_detail(&self.flow, distant)));
        *cache = Some((built.0, built.1.clone(), distant));
        built
    }
}

#[derive(Clone)]
struct Run {
    spec: Spec,
    model: Rc<Assembly>,
    path: Path,
    // Runtime fit belongs to a specific room revision. Never overwrite the
    // authored dimensions in the journal, recipe or undo history.
    revision: u64,
    scale: f32,
    lift: f32,
    floor: Option<Rc<[crate::navigation::Solid]>>,
    seating: Option<clearance::FloorSeating>,
    pose_cache: Option<motion::PoseCache>,
    slide: Option<Lift>,
    stroke: Option<Stroke>,
    /// Head distance along the open guide. The whole train must fit before
    /// reversing as a unit, including its last follower.
    distance: f64,
    /// Extra velocity along the guide, in m/s. Local to this run.
    kick: f64,
    /// Signed local travel, continuous across laps, refits and route edits.
    rolled: f64,
    spacing: f32,
    direction: f64,
    arrived: bool,
    pending_arrival: bool,
    stroke_resolved: bool,
    age: f64,
    frames: Vec<Frame>,
    pools: Vec<Pool>,
    trucks: Vec<train::Truck>,
    track: Rc<Batch>,
}

#[derive(Default, Clone)]
pub struct Fleet {
    runs: Vec<Run>,
    parked: Vec<ParkedPose>,
    view: Option<Rc<Vista>>,
    site: Option<Site>,
}

impl Game {
    pub(crate) fn arrived(&self, name: &str) -> bool {
        self.fleet.find(name).is_some_and(|r| r.arrived)
    }
}

fn pinned(request: &str) -> bool {
    request.contains(['[', ']', '(', ')'])
        || request.chars().any(|c| c.is_ascii_digit())
        || request.contains("exact")
        || request.contains("precise")
}

/// Resolve a named location in the player's request. A guessed pair of
/// endpoints can add its height to lift and fly above the ceiling. Keep
/// explicit scripts, coordinates, loops, multiple routes and retimes intact.
pub(crate) fn fit_request(before: &[Spec], after: &mut [Spec], request: &str) -> bool {
    if !request
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w == "aisle")
        || pinned(request)
    {
        return false;
    }
    let mut added = after
        .iter_mut()
        .filter(|p| !before.iter().any(|q| q.name.eq_ignore_ascii_case(&p.name)));
    let Some(new) = added.next() else {
        return false;
    };
    if added.next().is_some()
        || new.fit == Some(false)
        || new.mount.is_some()
        || new.pose.is_some()
        || new.travel == Travel::Loop
        || new.start.is_some()
    {
        return false;
    }
    if new.speed == 0. {
        return intent::fit_shuttle(new, request);
    }
    let Route::Points(points) = &new.route else {
        return false;
    };
    let [a, b] = &points[..] else {
        return false;
    };
    if (a[1] - b[1]).abs() > 0.1 || (a[0] - b[0]).abs() > 0.25 || (a[2] - b[2]).abs() < 1. {
        return false;
    }
    let lift = a[1].max(new.lift);
    if lift <= 1.8 {
        return false;
    }
    let reverse = a[2] > b[2];
    new.route = Route::Guide(Guide::Aisle);
    new.lift = lift;
    if reverse {
        new.speed = -new.speed;
    }
    true
}
