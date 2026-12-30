//! Address a generated assembly instead of individual trim meshes.
//! Keys come from the parcel grid, never the number of surviving props.
mod anchor;
use super::*;
pub use anchor::ExteriorAnchor;
use std::{collections::BTreeMap, ops::Range};

pub const KINDS: &[&str] = &[
    "building", "bridge", "lamp", "bench", "tree", "rock", "grass",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct District {
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Adjustment::empty")]
    pub patch: Adjustment,
    /// Sparse, fixed samples keyed by parcel ID. A selection contains
    /// either a uniform patch or samples, never executable script.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub samples: BTreeMap<u32, Adjustment>,
}
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Adjustment {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stretch: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lift: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dx: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dz: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub yaw: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roll: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spin: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bob: Option<f32>,
}
impl Adjustment {
    fn layer(&mut self, over: Self) {
        macro_rules! merge{($($k:ident),*)=>{$(self.$k=over.$k.or(self.$k);)*};}
        merge!(
            hidden, color, scale, stretch, lift, dx, dz, yaw, pitch, roll, spin, bob
        );
    }
}
impl District {
    pub(super) fn validate(&self) -> Result<(), &'static str> {
        let (kind, index) = self
            .target
            .split_once('.')
            .map_or((self.target.as_str(), None), |(k, i)| (k, Some(i)));
        if !KINDS.contains(&kind) || index.is_some_and(|i| i.parse::<u32>().is_err()) {
            return Err(
                "Use an outside group: building, tree, bridge, lamp, bench, rock or grass. A specific id is group.number.",
            );
        }
        if let Some([x, z, r]) = self.area
            && (!(0.05..=240.).contains(&r)
                || x.abs().max(z.abs()) > 138.
                || !vec2(x, z).is_finite())
        {
            return Err("Use [x,z,radius] with x,z in ±138 and radius 0.05–240 m.");
        }
        if self.samples.is_empty() {
            return self.patch.validate();
        }
        if index.is_some() || !self.patch.empty() || self.samples.contains_key(&0) {
            return Err("Use outsideEach on a group, with only positive lot IDs.");
        }
        self.samples.values().try_for_each(Adjustment::validate)
    }
}
impl Adjustment {
    fn empty(&self) -> bool {
        *self == Self::default()
    }
    fn validate(&self) -> Result<(), &'static str> {
        let p = self;
        if p.empty() {
            return Err("Supply an exterior change or use restoreOutside.");
        }
        if p.color.is_some_and(|c| c > 0xffffff) {
            return Err("Supply a valid RGB color.");
        }
        for (v, min, max) in [
            (p.scale, 0.05, 5.),
            (p.stretch, 0.1, 5.),
            (p.lift, -12., 64.),
            (p.dx, -90., 90.),
            (p.dz, -90., 90.),
            (p.yaw, -720., 720.),
            (p.pitch, -720., 720.),
            (p.roll, -720., 720.),
            (p.spin, -180., 180.),
            (p.bob, 0., 20.),
        ] {
            if v.is_some_and(|x| !(min..=max).contains(&x)) {
                return Err(
                    "Use scale 0.05–5, stretch 0.1–5, lift −12–64m, dx/dz ±90m, angles ±720°, spin ±180°/s, bob 0–20m.",
                );
            }
        }
        Ok(())
    }
}
impl District {
    pub fn matches(&self, kind: &str, key: u32, p: Vec2) -> bool {
        self.resolve(kind, key, p).is_some()
    }
    fn resolve(&self, kind: &str, key: u32, p: Vec2) -> Option<Adjustment> {
        if self.target != kind
            && !self
                .target
                .split_once('.')
                .is_some_and(|(s, id)| s == kind && id.parse::<u32>() == Ok(key))
        {
            return None;
        }
        if self
            .area
            .is_some_and(|[x, z, r]| p.distance_squared(vec2(x, z)) > r * r)
        {
            return None;
        }
        if self.samples.is_empty() {
            Some(self.patch)
        } else {
            self.samples.get(&key).copied()
        }
    }
}

/// Bounds cover the entire assembly, including projecting balconies. The
/// picking pass tests the individual parts, so bridge arches stay hollow.
#[derive(Clone, Debug)]
pub struct Parcel {
    pub kind: &'static str,
    pub key: u32,
    pub base: Vec2,
    pub range: Range<usize>,
    pub center: Vec3,
    pub half: Vec3,
}
impl Parcel {
    pub fn id(&self) -> String {
        format!("{}.{}", self.kind, self.key)
    }
}
impl Piece {
    /// Local parcel centre and half extents, including both distances of a plant.
    pub fn size(self) -> (Vec3, Vec3) {
        match self {
            Piece::Pine(_) => (Vec3::Y * 0.49, vec3(1.14, 0.56, 1.14)),
            Piece::Broadleaf(_) => (Vec3::Y * 0.49, vec3(1.17, 0.63, 1.17)),
            Piece::Rock(_) => (Vec3::Y * 0.1, vec3(1.36, 1.05, 1.36)),
            Piece::Spire => (Vec3::ZERO, vec3(1., 0.5, 1.)),
            Piece::Reed(_) => (Vec3::Y * 0.46, vec3(1.25, 0.58, 1.25)),
            _ => (Vec3::ZERO, Vec3::splat(0.5)),
        }
    }
}
pub(super) fn span(t: Mat4, e: Vec3) -> Vec3 {
    t.x_axis.truncate().abs() * e.x
        + t.y_axis.truncate().abs() * e.y
        + t.z_axis.truncate().abs() * e.z
}
fn bounds<'a>(items: impl IntoIterator<Item = &'a Instance>) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for i in items {
        let (base, r) = i.piece.size();
        let p = i.transform.transform_point3(base);
        let e = span(i.transform, r);
        lo = lo.min(p - e);
        hi = hi.max(p + e);
    }
    ((lo + hi) * 0.5, (hi - lo) * 0.5)
}
fn distance(p: Vec3, d: Vec3, h: Vec3) -> Option<f32> {
    interval(p, d, h).map(|(entry, _)| entry.max(0.))
}
fn interval(p: Vec3, d: Vec3, h: Vec3) -> Option<(f32, f32)> {
    let mut near = f32::NEG_INFINITY;
    let mut far = f32::INFINITY;
    for j in 0..3 {
        if d[j].abs() < 1e-7 {
            if p[j].abs() > h[j] {
                return None;
            }
        } else {
            let a = (-h[j] - p[j]) / d[j];
            let b = (h[j] - p[j]) / d[j];
            near = near.max(a.min(b));
            far = far.min(a.max(b));
            if near > far {
                return None;
            }
        }
    }
    (far >= 0.).then_some((near, far))
}
pub enum Target<'a> {
    Lot(&'a Parcel),
    Structure { name: &'a str, placement: usize },
}
/// A solid bounding box around a ring or arch would select empty space.
/// Cast against the real local triangles, preserving world-space t.
pub(super) fn triangle(p: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
    crossing(p, d, a, b, c).map(|(t, _)| t)
}
fn crossing(p: Vec3, d: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, Vec2)> {
    let e = b - a;
    let f = c - a;
    let h = d.cross(f);
    let det = e.dot(h);
    if det.abs() < 1e-9 {
        return None;
    }
    let s = p - a;
    let u = s.dot(h) / det;
    if !(0. ..=1.).contains(&u) {
        return None;
    }
    let q = s.cross(e);
    let v = d.dot(q) / det;
    if v < 0. || u + v > 1. {
        return None;
    }
    let t = f.dot(q) / det;
    (t >= 0.).then_some((t, vec2(u, v)))
}

// Adjacent triangles come from the same branch or leaf spray. Reject
// whole runs of them before testing the individual faces of a large tree.
const BATCH: usize = 16;
pub(super) struct Facets {
    faces: Vec<[Vec3; 3]>,
    bounds: Vec<(Vec3, Vec3)>,
}
impl Facets {
    fn new(faces: Vec<[Vec3; 3]>) -> Self {
        let bounds = faces
            .chunks(BATCH)
            .map(|batch| {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                for &v in batch.iter().flatten() {
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                ((lo + hi) * 0.5, (hi - lo) * 0.5 + 1e-5)
            })
            .collect();
        Self { faces, bounds }
    }
}

// GPUI uses a four-sided hip with an open base and capped 20-sided
// cylinders/cones. Posts are specified by diameter, spires by radius.
fn shell(piece: Piece) -> Facets {
    let (sides, base, top) = match piece {
        Piece::Roof => (4, 0.5, vec2(0.272, 0.03)),
        Piece::Post => (20, 0.5, Vec2::splat(0.5)),
        Piece::Spire => (20, 1., Vec2::splat(0.1)),
        _ => unreachable!(),
    };
    let rim = |i: usize| {
        let v = if sides == 4 {
            [Vec2::ONE, vec2(-1., 1.), -Vec2::ONE, vec2(1., -1.)][i]
        } else {
            let (s, c) = (i as f32 * std::f32::consts::TAU / sides as f32).sin_cos();
            vec2(s, c)
        };
        [
            vec3(v.x * base, -0.5, v.y * base),
            vec3(v.x * top.x, 0.5, v.y * top.y),
        ]
    };
    let mut faces = Vec::with_capacity(sides * 4);
    for i in 0..sides {
        let [a, b] = rim(i);
        let [c, d] = rim((i + 1) % sides);
        faces.extend([[a, c, b], [c, d, b], [b, d, Vec3::Y * 0.5]]);
        if piece != Piece::Roof {
            faces.push([a, c, Vec3::NEG_Y * 0.5]);
        }
    }
    Facets::new(faces)
}

// The same local faces are instanced across the entire watershed. Generate
// each template only on the first ray that survives both bounding boxes.
fn facets(piece: Piece, far: bool) -> Option<&'static Facets> {
    use std::sync::{LazyLock, OnceLock};
    static ROOF: LazyLock<Facets> = LazyLock::new(|| shell(Piece::Roof));
    static POST: LazyLock<Facets> = LazyLock::new(|| shell(Piece::Post));
    static SPIRE: LazyLock<Facets> = LazyLock::new(|| shell(Piece::Spire));
    static MESHES: [[OnceLock<Facets>; 6]; 6] = [const { [const { OnceLock::new() }; 6] }; 6];
    let (family, id, build): (usize, u8, fn(u8) -> Asset) = match piece {
        Piece::Roof => return Some(&ROOF),
        Piece::Post => return Some(&POST),
        Piece::Spire => return Some(&SPIRE),
        Piece::Pine(i) if far => (0, i, far_pine),
        Piece::Pine(i) => (1, i, pine),
        Piece::Broadleaf(i) if far => (2, i, |v| broadleaf(v, true)),
        Piece::Broadleaf(i) => (3, i, |v| broadleaf(v, false)),
        Piece::Rock(i) => (4, i, outcrop),
        Piece::Reed(i) => (5, i, sedge),
        _ => return None,
    };
    Some(
        MESHES[family]
            .get(id as usize)?
            .get_or_init(|| Facets::from_mesh(&build(id))),
    )
}

// The impact lives on the actual local face. Keep its barycentric weights so
// a reshaped landmark with the same topology can carry the contact with it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Patch {
    Block(Vec3, Vec3),
    Face {
        index: usize,
        count: usize,
        uv: Vec2,
        reverse: bool,
    },
}

impl Facets {
    fn from_mesh(mesh: &Asset) -> Self {
        let mut faces = Vec::with_capacity(mesh.triangles());
        for part in &mesh.parts {
            for tri in part.indices.as_chunks::<3>().0 {
                faces.push(tri.map(|i| Vec3::from_array(part.vertices[i as usize].position)));
            }
        }
        Facets::new(faces)
    }
    fn hit(&self, p: Vec3, d: Vec3, mut closest: f32) -> Option<(f32, Patch)> {
        let mut hit = None;
        for (block, &(center, half)) in self.bounds.iter().enumerate() {
            if !distance(p - center, d, half).is_some_and(|t| t < closest) {
                continue;
            }
            let start = block * BATCH;
            for (i, &[a, b, c]) in self.faces[start..].iter().take(BATCH).enumerate() {
                if let Some((t, uv)) = crossing(p, d, a, b, c)
                    && t < closest
                {
                    closest = t;
                    hit = Some((
                        t,
                        Patch::Face {
                            index: start + i,
                            count: self.faces.len(),
                            uv,
                            reverse: (b - a).cross(c - a).dot(d) > 0.,
                        },
                    ));
                }
            }
        }
        hit
    }
}

impl Assembly {
    fn faces(&self) -> &Facets {
        self.facets.get_or_init(|| Facets::from_mesh(&self.model))
    }
}
impl Instance {
    fn faces(&self, site: Option<Site>) -> Option<&'static Facets> {
        // Match the terrain renderer's detail choice at the static root.
        let root = self.transform.w_axis;
        let far = site.is_some_and(|s| {
            (vec2(root.x, root.z) - s.center)
                .abs()
                .cmpge(s.half + 29.)
                .any()
        });
        facets(self.piece, far)
    }
    fn hit(&self, p: Vec3, d: Vec3, site: Option<Site>, limit: f32) -> Option<(f32, Patch)> {
        let inv = self.transform.inverse();
        let p = inv.transform_point3(p);
        let d = inv.transform_vector3(d);
        let (base, half) = self.piece.size();
        let (near, far) = interval(p - base, d, half)?;
        if near >= limit {
            return None;
        }
        if let Some(mesh) = self.faces(site) {
            return mesh.hit(p, d, limit);
        }
        // A ray starting inside a solid meets its exit face, never a
        // fictitious plane at the eye.
        let t = if near >= 0. { near } else { far };
        if t >= limit {
            return None;
        }
        let mut point = p + d * t;
        let axis = point.abs().max_position();
        let mut normal = Vec3::ZERO;
        normal[axis] = point[axis].signum();
        point[axis] = normal[axis] * 0.5;
        Some((t, Patch::Block(point, normal)))
    }
}

fn motion_at(time: f32, [x, z, spin, bob]: [f32; 4]) -> (Vec3, Quat, Vec3) {
    let y = bob * (0.5 - 0.5 * (time * 0.86 + x * 0.23 + z * 0.19).cos());
    (
        vec3(x, 0., z),
        Quat::from_rotation_y(time * spin),
        Vec3::Y * y,
    )
}
pub(super) fn unspin(p: Vec3, d: Vec3, time: f32, motion: [f32; 4]) -> (Vec3, Vec3) {
    if motion[2] == 0. && motion[3] == 0. {
        return (p, d);
    }
    let (pivot, spin, lift) = motion_at(time, motion);
    let inv = spin.conjugate();
    (pivot + inv * (p - pivot - lift), inv * d)
}
impl Anchor {
    fn motion(&self) -> [f32; 4] {
        [
            self.transform.w_axis.x,
            self.transform.w_axis.z,
            self.spin,
            self.bob,
        ]
    }
}
enum Object<'a> {
    Parcel(&'a Parcel, usize),
    Landmark {
        group: &'a Assembly,
        copy: usize,
        plinth: bool,
    },
}

// A folded shot may have hundreds of short chords. Skip runs of adjacent
// parcels and foundation details, allowing for all phases of their motion.
// Only the surviving pieces need an inverse transform and a mesh test.
pub(super) struct PickBounds {
    lots: Vec<(Vec3, Vec3)>,
    fixed: Vec<usize>,
    fixed_bounds: Vec<(Vec3, Vec3)>,
}
fn candidates<'a, T>(
    items: &'a [T],
    groups: &'a [(Vec3, Vec3)],
    eye: Vec3,
    dir: Vec3,
    limit: f32,
) -> impl Iterator<Item = (usize, &'a T)> {
    items
        .chunks(BATCH)
        .zip(groups)
        .enumerate()
        .filter(move |(_, (_, (center, half)))| {
            distance(eye - *center, dir, *half + 0.0001).is_some_and(|t| t < limit)
        })
        .flat_map(|(i, (chunk, _))| {
            chunk
                .iter()
                .enumerate()
                .map(move |(j, p)| (i * BATCH + j, p))
        })
}

impl Vista {
    fn pick_bounds(&self) -> &PickBounds {
        self.picking.get_or_init(|| {
            let lots = self
                .parcels
                .chunks(BATCH)
                .map(|group| {
                    let mut lo = Vec3::splat(f32::INFINITY);
                    let mut hi = -lo;
                    for lot in group {
                        let motion = self.instances[lot.range.clone()]
                            .first()
                            .map_or([0.; 4], |i| i.motion);
                        let (p, h) = traverse::sway_bound(lot.center, lot.half, motion);
                        let c = vec3(p.x, lot.center.y, p.y);
                        let r = vec3(h.x, lot.half.y, h.y);
                        lo = lo.min(c - r);
                        hi = hi.max(c + r + Vec3::Y * motion[3]);
                    }
                    ((lo + hi) * 0.5, (hi - lo) * 0.5)
                })
                .collect();
            // Plinths precede the foundations. After that, authored lots
            // are emitted in order, interleaved with fixed quay and curb
            // stones. Those faces still block a ray and can carry a mark.
            let mut start = self.foundations.start;
            let mut fixed = Vec::new();
            for lot in &self.parcels {
                fixed.extend(start..lot.range.start);
                start = lot.range.end;
            }
            fixed.extend(start..self.instances.len());
            let fixed_bounds = fixed
                .chunks(BATCH)
                .map(|ids| bounds(ids.iter().map(|&i| &self.instances[i])))
                .collect();
            PickBounds {
                lots,
                fixed,
                fixed_bounds,
            }
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct GroundFace {
    indices: [usize; 3],
    uv: Vec2,
    water: bool,
}

fn interpolate([a, b, c]: [Vec3; 3], uv: Vec2) -> Vec3 {
    a + (b - a) * uv.x + (c - a) * uv.y
}

impl Vista {
    // Grid::finish lifts triangles with at least one submerged corner. The
    // renderer displaces those vertices using the independent weather clock.
    fn water_face(&self, land: [Vec3; 3], level: f32, clock: Option<f32>) -> Option<[Vec3; 3]> {
        if land.iter().all(|v| v.y >= level) {
            return None;
        }
        Some(land.map(|v| v.with_y(level + clock.map_or(0., |t| self.swell(vec2(v.x, v.z), t)))))
    }
    fn level(&self) -> Option<f32> {
        Some(self.water.parts.first()?.vertices.first()?.position[1])
    }
    /// Terrain only, measured in metres along a normalized view ray.
    /// Step to the next nonuniform grid boundary and test the two exact
    /// rendered triangles. A silhouette can be thinner than a sample step.
    pub fn surface_hit(&self, eye: Vec3, dir: Vec3, limit: f32) -> Option<f32> {
        self.ground_contact(eye, dir, limit, None).map(|(t, _)| t)
    }
    fn ground_contact(
        &self,
        eye: Vec3,
        dir: Vec3,
        limit: f32,
        clock: Option<f32>,
    ) -> Option<(f32, GroundFace)> {
        let vertices = &self.land.parts.first()?.vertices;
        let mut nearest = limit;
        let mut hit = None;
        let sea = self.level().filter(|&y| {
            let wave = if clock.is_some() {
                self.wave_scale * 0.025
            } else {
                0.
            };
            let end = eye.y + dir.y * limit;
            (clock.is_some() || dir.y < 0.)
                && eye.y.min(end) <= y + wave
                && eye.y.max(end) >= y - wave
        });
        let (mut i, mut j) = (index(eye.x), index(eye.z));
        let boundary = |k: usize, start: f32, d: f32| {
            if d.abs() < 1e-6 {
                return f32::INFINITY;
            }
            (AXIS[k + usize::from(d > 0.)] - start) / d
        };
        let vertex = |i: usize| Vec3::from_array(vertices[i].position);
        while i < N - 1 && j < N - 1 {
            let k = i + j * N;
            for mid in [k + 1, k + N] {
                let indices = [k, mid, k + N + 1];
                let land = indices.map(vertex);
                let [a, b, c] = land;
                if let Some((t, uv)) = crossing(eye, dir, a, b, c)
                    && t < nearest
                {
                    nearest = t;
                    hit = Some((
                        t,
                        GroundFace {
                            indices,
                            uv,
                            water: false,
                        },
                    ));
                }
                if let Some(level) = sea
                    && let Some([a, b, c]) = self.water_face(land, level, clock)
                    && let Some((t, uv)) = crossing(eye, dir, a, b, c)
                    && t > 0.
                    && t < nearest
                    && interpolate([a, b, c], uv).y > interpolate(land, uv).y
                {
                    nearest = t;
                    hit = Some((
                        t,
                        GroundFace {
                            indices,
                            uv,
                            water: true,
                        },
                    ));
                }
            }
            let x = boundary(i, eye.x, dir.x);
            let z = boundary(j, eye.z, dir.z);
            if x.min(z) >= nearest {
                break;
            }
            if x <= z {
                i = if dir.x > 0. { i + 1 } else { i.wrapping_sub(1) };
            }
            if z <= x {
                j = if dir.z > 0. { j + 1 } else { j.wrapping_sub(1) };
            }
        }
        hit
    }
    /// Include the underside of every playable deck and track. A walker
    /// in the valley should never target a house through its foundations.
    pub fn foundation_hit(&self, eye: Vec3, dir: Vec3) -> Option<f32> {
        self.fixed_contact(eye, dir, f32::INFINITY, self.foundations.len())
            .map(|(t, _, _)| t)
    }
    fn fixed_contact(
        &self,
        eye: Vec3,
        dir: Vec3,
        mut closest: f32,
        count: usize,
    ) -> Option<(f32, usize, Patch)> {
        let mut hit = None;
        let map = self.pick_bounds();
        for (slot, &index) in candidates(&map.fixed[..count], &map.fixed_bounds, eye, dir, closest)
        {
            let part = &self.instances[index];
            if let Some((t, patch)) = part.hit(eye, dir, self.site, closest) {
                closest = t;
                hit = Some((t, slot, patch));
            }
        }
        hit
    }
    /// Pick a generated parcel unless a nearer landmark hides it.
    pub fn pick(&self, eye: Vec3, dir: Vec3, time: f32, limit: f32) -> Option<&Parcel> {
        match self.target(eye, dir, time, limit) {
            Some(Target::Lot(parcel)) => Some(parcel),
            _ => None,
        }
    }
    /// Ray direction is normalized in metres. The same pivot and time as
    /// the GPU are used even when the object is spinning or suspended.
    pub fn target(&self, eye: Vec3, dir: Vec3, time: f32, limit: f32) -> Option<Target<'_>> {
        self.target_at(eye, dir, time, limit)
            .map(|(target, _)| target)
    }
    /// Return the visible surface, including the actual distance for hand tools.
    pub fn target_at(
        &self,
        eye: Vec3,
        dir: Vec3,
        time: f32,
        limit: f32,
    ) -> Option<(Target<'_>, f32)> {
        let (t, object, _) = self.object_hit(eye, dir, time, limit)?;
        let target = match object {
            Object::Parcel(group, _) => Target::Lot(group),
            Object::Landmark { group, copy, .. } => Target::Structure {
                name: &group.name,
                placement: copy + 1,
            },
        };
        Some((target, t))
    }
    fn object_hit(
        &self,
        eye: Vec3,
        dir: Vec3,
        time: f32,
        mut closest: f32,
    ) -> Option<(f32, Object<'_>, Patch)> {
        let mut hit = None;
        for (_, group) in candidates(&self.parcels, &self.pick_bounds().lots, eye, dir, closest) {
            let items = &self.instances[group.range.clone()];
            let Some(first) = items.first() else {
                continue;
            };
            let (p, d) = unspin(eye, dir, time, first.motion);
            if !distance(p - group.center, d, group.half).is_some_and(|t| t < closest) {
                continue;
            }
            for (slot, part) in items.iter().enumerate() {
                if let Some((t, patch)) = part.hit(p, d, self.site, closest) {
                    closest = t;
                    hit = Some((t, Object::Parcel(group, slot), patch));
                }
            }
        }
        for group in &self.assemblies {
            for (copy, a) in group.anchors.iter().enumerate() {
                if let Some(idx) = a.plinth
                    && let Some((t, patch)) = self.instances[idx].hit(eye, dir, self.site, closest)
                {
                    closest = t;
                    hit = Some((
                        t,
                        Object::Landmark {
                            group,
                            copy,
                            plinth: true,
                        },
                        patch,
                    ));
                }
                let (p, d) = unspin(eye, dir, time, a.motion());
                let m = a.transform.inverse();
                let p = m.transform_point3(p);
                let d = m.transform_vector3(d);
                if distance(p - group.center, d, group.half).is_some_and(|t| t < closest)
                    && let Some((t, patch)) = group.faces().hit(p, d, closest)
                {
                    closest = t;
                    hit = Some((
                        t,
                        Object::Landmark {
                            group,
                            copy,
                            plinth: false,
                        },
                        patch,
                    ));
                }
            }
        }
        hit
    }
}

pub(super) struct Begin(usize, usize);
impl Grid {
    pub(super) fn mark(&self, out: &[Instance]) -> Begin {
        Begin(out.len(), self.lighting.len())
    }
    pub(super) fn group(
        &mut self,
        start: Begin,
        f: &Field,
        out: &mut Vec<Instance>,
        kind: &'static str,
        key: u32,
        base: Vec2,
    ) {
        if start.0 == out.len() {
            return;
        }
        let mut patch = Adjustment::default();
        for change in &f.spec.districts {
            if let Some(over) = change.resolve(kind, key, base) {
                patch.layer(over);
            }
        }
        // Trailing, non-solid planting follows its span. Keep the crossing's
        // original pivot and clearance for edits, then bound the whole group
        // again below for picking and culling.
        let parts = &out[start.0..];
        let rigid = if kind == "bridge" && patch != Adjustment::default() {
            &parts[..parts.partition_point(|i| !matches!(i.piece, Piece::Reed(_)))]
        } else {
            parts
        };
        let (mut center, mut half) = bounds(rigid);
        if patch.hidden == Some(true) {
            out.truncate(start.0);
            self.lighting.truncate(start.1);
        } else if patch != Adjustment::default() {
            let lift = patch.lift.unwrap_or_default();
            let spin = patch.spin.unwrap_or_default().to_radians();
            let bob = patch.bob.unwrap_or_default();
            let scale = patch.scale.unwrap_or(1.);
            let rotation = Quat::from_euler(
                glam::EulerRot::YXZ,
                patch.yaw.unwrap_or_default().to_radians(),
                patch.pitch.unwrap_or_default().to_radians(),
                patch.roll.unwrap_or_default().to_radians(),
            );
            let stretch = patch.stretch.unwrap_or(1.);
            let orient = Mat4::from_scale_rotation_translation(
                vec3(1., stretch, 1.) * scale,
                rotation,
                Vec3::ZERO,
            );
            let ext = span(orient, half);
            let mut radius = vec2(ext.x, ext.z);
            if spin != 0. {
                radius = Vec2::splat(radius.length());
            }
            let mut q = vec2(
                center.x + patch.dx.unwrap_or_default(),
                center.z + patch.dz.unwrap_or_default(),
            );
            let original = vec2(center.x, center.z);
            if radius.max_element() > 54. || ext.y > 66. {
                self.invalid =
                    Some("This exterior piece would be too big. Reduce scale, stretch or tilt.");
                return;
            }
            if q != original || radius.x > half.x + 0.001 || radius.y > half.z + 0.001 {
                // Set the new footprint back from a playable area, exactly
                // like a builder would when widening a plot. Never cover a
                // platform or an active railway with scenery-only geometry.
                let margin = f.site.half + radius + 0.15;
                let mut delta = q - f.site.center;
                if delta.abs().cmplt(margin).all() {
                    let distance = margin - delta.abs();
                    let axis = if distance.x < distance.y { 0 } else { 1 };
                    delta[axis] = margin[axis] * delta[axis].signum();
                    q = f.site.center + delta;
                }
                if let Some([x, w, _]) = f.site.corridor {
                    let r = w + radius.x + 0.2;
                    if (q.x - x).abs() < r {
                        q.x = x + (q.x - x).signum() * r;
                        if (q - f.site.center).abs().cmplt(margin).all() {
                            q.x = x - (q.x - x).signum() * r;
                        }
                    }
                }
            }
            if q.length() > 123. && q.distance_squared(original) > 0.001 {
                self.invalid =
                    Some("The new position is beyond the visible landscape. Use a closer target.");
                return;
            }
            let slope = self.sample(q) - self.sample(original);
            let y = center.y + ext.y - half.y + lift + slope;
            let next = vec3(q.x, y, q.y);
            let m = Mat4::from_translation(next) * orient * Mat4::from_translation(-center);
            for part in &mut out[start.0..] {
                part.transform = m * part.transform;
                part.motion = [q.x, q.y, spin, bob];
                if let Some(tint) = patch.color {
                    if !matches!(part.piece, Piece::Light | Piece::Lantern) {
                        let brightness = |c: u32| {
                            ((c >> 16) as f32 * 0.26
                                + ((c >> 8) & 255) as f32 * 0.59
                                + (c & 255) as f32 * 0.15)
                                / 255.
                        };
                        let v = 0.54 + brightness(part.color) * 0.79;
                        let channel =
                            |k: u32| ((((tint >> k) & 255) as f32 * v).min(255.) as u32) << k;
                        part.color = channel(16) | channel(8) | channel(0);
                    } else {
                        part.color = tint;
                    }
                }
            }
            // A baked pool cannot follow an animated span. Keep the moving
            // lanterns, deck lighting and their reflections in the render pass.
            if kind == "bridge" && (spin != 0. || bob != 0.) {
                self.lighting.truncate(start.1);
            }
            // The glass moves laterally when a bridge is tilted. Its
            // instance and spill were emitted together, in matching order.
            let mut lamps = out[start.0..]
                .iter()
                .filter(|part| part.piece == Piece::Lantern);
            for (p, radius, brightness) in &mut self.lighting[start.1..] {
                let v = if kind == "bridge"
                    && let Some(lamp) = lamps.next()
                {
                    lamp.transform.w_axis.truncate()
                } else {
                    m.transform_point3(vec3(p.x, center.y, p.y))
                };
                *p = vec2(v.x, v.z);
                *radius *= scale;
                *brightness /= 1. + lift.abs() * 0.7 + bob * 0.34 + spin.abs();
            }
            (center, half) = bounds(&out[start.0..]);
        }
        self.parcels.push(Parcel {
            kind,
            key,
            base,
            range: start.0..out.len(),
            center,
            half,
        });
    }
}
