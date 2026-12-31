//! Reusable mesh library. Parameters are linear measurements in metres and
//! sRGB tints. An asset's visual geometry and boxes always come from one recipe.
use bytemuck::{Pod, Zeroable};
use dream_scenery::Asset;
use glam::{Mat4, Quat, Vec2, Vec3, vec2, vec3};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    f32::consts::{PI, TAU},
    rc::Rc,
};

pub const GOLD: Paint = Paint::new(0xd7a867, 0.29, 0.84, 0., 18.);
pub const BRONZE: Paint = Paint::new(0x9f6944, 0.31, 0.7, 0., 18.);
pub const TIMBER: Paint = Paint::new(0x6b3a2c, 0.40, 0., 0., 13.);
pub const IVORY: Paint = Paint::new(0xffedd2, 0.48, 0., 0., 0.);
pub const BULB: Paint = Paint::new(0xffc577, 0.21, 0.1, 3.6, 4.);
pub const FIRE: Paint = Paint::new(0xffae41, 0.21, 0., 4.6, 10.);
pub const GLASS: Paint = Paint::new(0x8ba7b5, 0.12, 0.46, 0., 0.);
pub const RUG: Paint = Paint::new(0x822635, 0.79, 0., 0., 3.);
pub const SHADOW: Paint = Paint([0., 0., 0., 0.74], [1., 0., 0., 6.]);
pub const WHITE: Paint = Paint([1.; 4], [-1., 0., 0., 0.]);
pub const fn rgb(hex: u32) -> [f32; 4] {
    [
        ((hex >> 16) & 255) as f32 / 255.,
        ((hex >> 8) & 255) as f32 / 255.,
        (hex & 255) as f32 / 255.,
        1.,
    ]
}

#[derive(Clone, Copy, Debug)]
pub struct Paint(pub [f32; 4], pub [f32; 4]);
impl Paint {
    pub const fn new(c: u32, rough: f32, metal: f32, emit: f32, style: f32) -> Self {
        Self(rgb(c), [rough, metal, emit, style])
    }
    pub const fn plain(c: u32) -> Self {
        Self::new(c, 0.59, 0., 0., 0.)
    }
    pub const fn stone(c: u32) -> Self {
        Self::new(c, 0.54, 0., 0., 2.)
    }
    pub fn alpha(mut self, v: f32) -> Self {
        self.0[3] = v;
        self
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Shape {
    Block,
    /// Shared lattice for bending outdoor architecture on the GPU.
    Course([u16; 3]),
    Roof,
    Cylinder,
    Gem,
    Sphere,
    Rose,
    Cone,
    Plane,
    Veil,
    Tulle,
    Velvet,
    Filigree,
    Ferrule,
    Baluster,
    Flute(bool),
    Joinery(crate::moulding::Moulding),
    Dragon(crate::dragon::Section),
    Recipe(&'static str, u32, u32, bool),
    Setting(dream_scenery::TablePart, bool),
    Craft(usize, bool),
    Moving(u64, usize, bool),
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Instance {
    pub transform: Mat4,
    pub tint: [f32; 4],
    pub params: [f32; 4],
    /// Shared horizontal pivot, angular velocity and bob height.
    pub motion: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub tint: [f32; 4],
    pub params: [f32; 4],
}
#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}
#[derive(Default, Clone)]
pub struct Batch {
    pub streets: Vec<crate::thoroughfare::Street>,
    pub traffic: Vec<crate::thoroughfare::Traffic>,
    pub opaque: BTreeMap<Shape, Vec<Instance>>,
    pub alpha: BTreeMap<Shape, Vec<Instance>>,
    // Opaque batches created from a design. Craft and Moving slots also
    // contain set pieces, vehicles and first-person meshes.
    pub designs: Vec<Shape>,
    authored: Vec<Rc<Asset>>,
    settings: BTreeMap<dream_scenery::TablePart, Rc<Asset>>,
}
// The render pass and the room ray can revisit different recipes each frame.
// Keep the same budget, evicting the least recently used mesh.
const RECIPE_CAPACITY: usize = 40;
type RecipeKey = (&'static str, u32, u32);
type Assets = VecDeque<(RecipeKey, Rc<Asset>)>;
thread_local! {static ASSETS:RefCell<Assets>=const{RefCell::new(VecDeque::new())};}

fn gravity_key(kind: &str, g: f32) -> u32 {
    if matches!(kind, "waterfall" | "fountain") {
        g.to_bits()
    } else {
        1_f32.to_bits()
    }
}

fn cached(cache: &mut Assets, key: RecipeKey) -> Option<Rc<Asset>> {
    let pos = cache.iter().rposition(|(k, _)| *k == key)?;
    if pos + 1 < cache.len() {
        let entry = cache.remove(pos)?;
        cache.push_back(entry);
    }
    Some(cache.back()?.1.clone())
}

fn remember(cache: &mut Assets, key: RecipeKey, asset: Rc<Asset>) {
    if cache.len() >= RECIPE_CAPACITY {
        cache.pop_front();
    }
    cache.push_back((key, asset));
}

// Build the new room's missing meshes in parallel. All Rc handles and cache
// mutations stay on the game thread. Placement and collision still consume
// the resulting meshes in the authored order.
pub(super) fn prepare_recipes(keys: impl Iterator<Item = (&'static str, u32)>, gravity: f32) {
    use rayon::prelude::*;
    if rayon::current_num_threads() == 1 {
        return;
    }
    let missing = ASSETS.with_borrow_mut(|cache| {
        let mut missing = Vec::new();
        for (kind, seed) in keys.take(RECIPE_CAPACITY) {
            let key = (kind, seed, gravity_key(kind, gravity));
            if !missing.contains(&key) && cached(cache, key).is_none() {
                missing.push(key);
            }
        }
        // Evict before allocating. A room switch can replace several large
        // trees at once, and the active room has just promoted its hits.
        if missing.len() > 1 {
            let evict = (cache.len() + missing.len()).saturating_sub(RECIPE_CAPACITY);
            cache.drain(..evict);
        }
        missing
    });
    if missing.len() < 2 {
        return;
    }
    let meshes: Vec<_> = missing
        .into_par_iter()
        .map(|key @ (kind, seed, g)| {
            (
                key,
                dream_scenery::with_gravity(kind, seed, f32::from_bits(g)),
            )
        })
        .collect();
    ASSETS.with_borrow_mut(|cache| {
        for (key, asset) in meshes {
            if let Some(asset) = asset {
                remember(cache, key, Rc::new(asset));
            }
        }
    });
}

pub fn recipe(kind: &'static str, seed: u32, g: u32) -> Option<Rc<Asset>> {
    ASSETS.with_borrow_mut(|cache| {
        let key = (kind, seed, g);
        if let Some(asset) = cached(cache, key) {
            return Some(asset);
        }
        let a = Rc::new(dream_scenery::with_gravity(kind, seed, f32::from_bits(g))?);
        remember(cache, key, a.clone());
        Some(a)
    })
}
pub fn transform(p: Vec3, scale: Vec3, rot: Quat) -> Mat4 {
    Mat4::from_scale_rotation_translation(scale, rot, p)
}
pub fn at(p: Vec3, yaw: f32) -> Mat4 {
    Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), p)
}
pub fn radial(a: f32) -> Vec3 {
    vec3(a.sin(), 0., a.cos())
}
pub fn hash(i: usize) -> f32 {
    let n = (i as u32).wrapping_mul(747796405).wrapping_add(2891336453);
    let w = ((n >> ((n >> 28) + 4)) ^ n).wrapping_mul(277803737);
    ((w >> 22) ^ w) as f32 / (u32::MAX as f32)
}
pub(crate) fn translucent(part: &dream_scenery::Part) -> bool {
    part.color[3] < 0.999 || matches!(dream_scenery::material_id(&part.material), 15 | 17 | 18)
}
pub fn mesh_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
impl Batch {
    pub fn mark_design(&mut self, key: Shape) {
        if self.opaque.contains_key(&key) {
            self.designs.push(key);
        }
    }
    pub fn put(&mut self, key: Shape, m: Mat4, paint: Paint) {
        self.moving(key, m, paint, [0.; 4]);
    }
    pub fn moving(&mut self, key: Shape, m: Mat4, paint: Paint, motion: [f32; 4]) {
        let map = if paint.0[3] < 0.999 {
            &mut self.alpha
        } else {
            &mut self.opaque
        };
        map.entry(key).or_default().push(Instance {
            transform: m,
            tint: paint.0,
            params: paint.1,
            motion,
        });
    }
    pub fn asset(&mut self, name: &'static str, seed: u32, m: Mat4) -> Option<Rc<Asset>> {
        self.asset_at_gravity(name, seed, m, 1.)
    }
    pub fn asset_at_gravity(
        &mut self,
        name: &'static str,
        seed: u32,
        m: Mat4,
        g: f32,
    ) -> Option<Rc<Asset>> {
        let g = gravity_key(name, g);
        let source = recipe(name, seed, g)?;
        self.place(&source, m, |alpha| Shape::Recipe(name, seed, g, alpha));
        Some(source)
    }
    pub(crate) fn setting(&mut self, part: dream_scenery::TablePart, m: Mat4) {
        let asset = self
            .settings
            .entry(part)
            .or_insert_with(|| Rc::new(part.asset()))
            .clone();
        self.place(&asset, m, |alpha| Shape::Setting(part, alpha));
    }
    /// An opaque generated mesh with one continuous procedural finish.
    pub fn painted(&mut self, source: Asset, m: Mat4, finish: Paint) {
        if !source.parts.is_empty() {
            let slot = self.authored.len();
            self.authored.push(Rc::new(source));
            self.put(Shape::Craft(slot, false), m, finish);
        }
    }
    pub(crate) fn source(&self, key: Shape) -> Option<Rc<Asset>> {
        match key {
            Shape::Recipe(kind, seed, g, _) => recipe(kind, seed, g),
            Shape::Setting(part, _) => self.settings.get(&part).cloned(),
            Shape::Craft(slot, _) | Shape::Moving(_, slot, _) => self.authored.get(slot).cloned(),
            _ => None,
        }
    }
    pub fn bounds(&self, key: Shape) -> Option<(Vec3, Vec3)> {
        if matches!(key, Shape::Block | Shape::Course(_) | Shape::Roof) {
            return Some((Vec3::ZERO, Vec3::splat(0.5)));
        }
        let Shape::Craft(slot, _) = key else {
            return None;
        };
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for v in self.authored[slot].parts.iter().flat_map(|p| &p.vertices) {
            let p = Vec3::from_array(v.position);
            lo = lo.min(p);
            hi = hi.max(p);
        }
        Some(((hi + lo) * 0.5, (hi - lo) * 0.5))
    }
    /// Register opaque geometry separately so a distance mesh can use the
    /// same instances as the near mesh without submitting a second draw.
    pub fn register_opaque(&mut self, source: Asset) -> Shape {
        let slot = self.authored.len();
        self.authored.push(Rc::new(source));
        Shape::Craft(slot, false)
    }
    /// The caller supplies one set of opaque instances, all with the same topology.
    pub fn repeated(&mut self, source: Asset, draws: Vec<Instance>) {
        if !draws.is_empty() {
            let shape = self.register_opaque(source);
            self.opaque.insert(shape, draws);
        }
    }
    pub fn authored(&mut self, source: Rc<Asset>, m: Mat4) -> Shape {
        let slot = self.authored.len();
        self.place(&source, m, |alpha| Shape::Craft(slot, alpha));
        self.authored.push(source);
        Shape::Craft(slot, false)
    }
    /// A runtime assembly can outlive several room revisions. Slots give
    /// access to this batch's mesh, IDs keep unrelated revisions distinct.
    pub fn mover(
        &mut self,
        id: u64,
        source: Rc<Asset>,
        poses: impl Iterator<Item = Mat4>,
    ) -> Shape {
        self.mover_with(id, source, poses, [0.; 4])
    }
    pub fn mover_with(
        &mut self,
        id: u64,
        source: Rc<Asset>,
        poses: impl Iterator<Item = Mat4>,
        motion: [f32; 4],
    ) -> Shape {
        let slot = self.authored.len();
        for pose in poses {
            self.place_with(
                &source,
                pose,
                |alpha| Shape::Moving(id, slot, alpha),
                motion,
            );
        }
        self.authored.push(source);
        Shape::Moving(id, slot, false)
    }
    fn place(&mut self, source: &Asset, m: Mat4, key: impl Fn(bool) -> Shape) {
        self.place_with(source, m, key, [0.; 4]);
    }
    fn place_with(
        &mut self,
        source: &Asset,
        m: Mat4,
        key: impl Fn(bool) -> Shape,
        motion: [f32; 4],
    ) {
        for alpha in [false, true] {
            if !source
                .parts
                .iter()
                .any(|p| translucent(p) == alpha && !p.indices.is_empty())
            {
                continue;
            }
            let batch = if alpha {
                &mut self.alpha
            } else {
                &mut self.opaque
            };
            batch.entry(key(alpha)).or_default().push(Instance {
                transform: m,
                tint: WHITE.0,
                params: WHITE.1,
                motion,
            });
        }
    }
    pub fn block(&mut self, p: Vec3, size: Vec3, paint: Paint) {
        self.put(Shape::Block, transform(p, size, Quat::IDENTITY), paint);
    }
    pub fn disc(&mut self, p: Vec3, r: f32, h: f32, paint: Paint) {
        self.put(
            Shape::Cylinder,
            transform(p, vec3(r, h, r), Quat::IDENTITY),
            paint,
        );
    }
    pub fn oval(&mut self, p: Vec3, extent: Vec3, paint: Paint) {
        self.put(Shape::Gem, transform(p, extent, Quat::IDENTITY), paint);
    }
    pub fn rod(&mut self, a: Vec3, b: Vec3, r: f32, paint: Paint) {
        let v = b - a;
        if v.length_squared() < 1e-10 {
            return;
        }
        self.put(
            Shape::Cylinder,
            transform(
                (a + b) * 0.5,
                vec3(r, v.length(), r),
                Quat::from_rotation_arc(Vec3::Y, v.normalize()),
            ),
            paint,
        )
    }
    pub fn shade(&mut self, p: Vec3, w: f32, d: f32) {
        self.put(
            Shape::Plane,
            transform(p, vec3(w, 1., d), Quat::IDENTITY),
            SHADOW,
        );
    }
    pub fn flowers(&mut self, base: Mat4, r: f32, count: usize, seed: usize) {
        let shades = [0xf6c9b4, 0x9f2949, 0xfce6bb, 0xdb786e, 0xd29aae, 0xfddec2];
        for i in 0..count {
            let a = i as f32 * 2.39996 + seed as f32;
            let h = 0.08 + 0.86 * (i as f32 / count as f32);
            let q = (radial(a) * (1. - h * h).sqrt() + Vec3::Y * h) * r;
            let normal = q.normalize();
            let rose = Paint::plain(shades[(i + seed) % shades.len()]);
            let k = r * (0.15 + hash(i + seed) * 0.14);
            let local =
                base * Mat4::from_rotation_translation(Quat::from_rotation_arc(Vec3::Y, normal), q);
            self.put(
                Shape::Rose,
                local * Mat4::from_scale(Vec3::splat(k * 1.12)),
                rose,
            );
            self.put(
                Shape::Gem,
                local
                    * Mat4::from_translation(Vec3::Y * k * 0.78)
                    * Mat4::from_scale(Vec3::splat(k * 0.167)),
                Paint::plain(0xe9aa70),
            );
            if i % 2 == 0 {
                let leaf = local
                    * Mat4::from_rotation_translation(
                        Quat::from_rotation_z(0.7),
                        vec3(k * 0.65, -k * 0.85, 0.),
                    );
                self.put(
                    Shape::Gem,
                    leaf * Mat4::from_scale(vec3(k * 0.57, k * 1.8, k * 0.42)),
                    Paint::plain(0x31544a),
                );
            }
        }
    }
}

impl Mesh {
    fn vertex(&mut self, p: Vec3, n: Vec3, uv: Vec2) {
        self.vertices.push(Vertex {
            position: p.to_array(),
            normal: n.to_array(),
            uv: uv.to_array(),
            tint: [1.; 4],
            params: [0.6, 0., 0., 0.],
        });
    }
    pub(crate) fn patch(&mut self, nx: u32, ny: u32, f: impl Fn(f32, f32) -> (Vec3, Vec3)) {
        let start = self.vertices.len() as u32;
        for y in 0..=ny {
            for x in 0..=nx {
                let u = x as f32 / nx as f32;
                let v = y as f32 / ny as f32;
                let (p, n) = f(u, v);
                self.vertex(p, n, vec2(u, v));
                if y < ny && x < nx {
                    let a = start + y * (nx + 1) + x;
                    let b = a + nx + 1;
                    self.indices
                        .extend_from_slice(&[a, a + 1, b, a + 1, b + 1, b]);
                }
            }
        }
    }
    /// Join the faces of a box along its edges and corners. These triangles
    /// have no area until building() draws each face in from its edges.
    fn arrises(&mut self) {
        for v in &mut self.vertices {
            v.params[2] = -1.;
        }
        let same = |p: Vec3| {
            let at = |v: &Vertex| Vec3::from_array(v.position);
            (0..24u32)
                .filter(|&i| at(&self.vertices[i as usize]) == p)
                .collect::<Vec<_>>()
        };
        let mut seams = vec![];
        for i in 0..8 {
            let sign = |bit: usize| if i >> bit & 1 == 0 { -0.5 } else { 0.5 };
            let corner = same(vec3(sign(0), sign(1), sign(2)));
            seams.extend_from_slice(&corner);
            for axis in 0..3 {
                let mut end = vec3(sign(0), sign(1), sign(2));
                if end[axis] > 0. {
                    continue;
                }
                end[axis] = 0.5;
                let far = same(end);
                // Vertices at both ends list the faces in the same order.
                let shared: Vec<_> = (0..3)
                    .filter(|&k| self.vertices[corner[k] as usize].normal[axis] == 0.)
                    .collect();
                let [a, b] = [shared[0], shared[1]];
                seams.extend_from_slice(&[corner[a], corner[b], far[a], corner[b], far[b], far[a]]);
            }
        }
        self.indices.extend(seams);
    }
    fn turn(&mut self, sides: u32, profile: &[(f32, f32)]) {
        for pair in profile.windows(2) {
            let [(r, h), (r2, h2)] = [pair[0], pair[1]];
            self.patch(sides, 1, |u, v| {
                let x = radial(u * TAU);
                (
                    x * (r + v * (r2 - r)) + Vec3::Y * (h + v * (h2 - h)),
                    (x * (h2 - h) - Vec3::Y * (r2 - r)).normalize(),
                )
            })
        }
    }
    pub fn make(key: Shape, batch: &Batch) -> Self {
        let mut s = Self::default();
        match key {
            Shape::Dragon(part) => return crate::dragon::mesh(part),
            Shape::Joinery(part) => return part.mesh(),
            Shape::Filigree => {
                // Paired gold wires form four loops on each side of the glass.
                // The openwork and its cross section are shared by every edge.
                for i in 0..4 {
                    let face = radial(i as f32 * TAU / 4.);
                    let across = Vec3::Y.cross(face);
                    for side in [-1., 1.] {
                        s.patch(3, 24, |u, v| {
                            let (wave, slope) = (v * TAU * 2.).sin_cos();
                            let p = face * (1.24 + 0.15 * wave * wave)
                                + across * (0.94 * side * wave)
                                + Vec3::Y * (v - 0.5);
                            let (sin, cos) = (u * TAU).sin_cos();
                            let n = face * cos + across * sin;
                            let tilt = (cos * 0.30 * wave + sin * 0.94 * side) * slope * TAU * 2.;
                            (p + n * 0.19, n - Vec3::Y * tilt)
                        });
                    }
                }
            }
            Shape::Baluster => {
                // Turned marble foot, a cove and narrow neck with a double bead.
                s.turn(
                    28,
                    &[
                        (0., -0.5),
                        (0.95, -0.5),
                        (1., -0.47),
                        (1., -0.421),
                        (0.96, -0.41),
                        (0.87, -0.405),
                        (0.89, -0.38),
                        (0.85, -0.32),
                        (0.67, -0.265),
                        (0.65, -0.246),
                        (0.7, -0.23),
                        (0.7, -0.213),
                        (0.59, -0.204),
                        (0.5, -0.164),
                        (0.41, -0.072),
                        (0.345, 0.039),
                        (0.32, 0.232),
                        (0.365, 0.334),
                        (0.61, 0.373),
                        (0.745, 0.383),
                        (0.767, 0.397),
                        (0.751, 0.421),
                        (0.56, 0.44),
                        (0.57, 0.464),
                        (0.6, 0.48),
                        (0.59, 0.5),
                        (0., 0.5),
                    ],
                );
            }
            Shape::Ferrule => {
                // Recessed waist between two beaded rims.
                s.turn(
                    12,
                    &[
                        (0.94, -0.5),
                        (1.54, -0.45),
                        (1.64, -0.32),
                        (1.26, -0.18),
                        (1.26, 0.18),
                        (1.64, 0.32),
                        (1.54, 0.45),
                        (0.94, 0.5),
                    ],
                );
            }
            Shape::Flute(liquid) => {
                // A low foot, stem and tulip cut as a single profile. The
                // liquid is inset to leave the glass visible at the meniscus.
                let profile: &[(f32, f32)] = if liquid {
                    &[
                        (0., 0.069),
                        (0.011, 0.071),
                        (0.02, 0.08),
                        (0.024, 0.096),
                        (0.0258, 0.131),
                        (0.0248, 0.135),
                        (0.023, 0.1336),
                        (0., 0.1334),
                    ]
                } else {
                    &[
                        (0., -0.062),
                        (0.031, -0.062),
                        (0.033, -0.061),
                        (0.032, -0.059),
                        (0.013, -0.058),
                        (0.004, -0.053),
                        (0.0027, -0.04),
                        (0.0025, 0.045),
                        (0.004, 0.057),
                        (0.014, 0.069),
                        (0.023, 0.079),
                        (0.026, 0.097),
                        (0.0276, 0.129),
                        (0.025, 0.17),
                        (0.024, 0.171),
                        (0.0229, 0.17),
                    ]
                };
                s.turn(24, profile);
            }
            Shape::Roof => {
                // A truncated, four-sided hip roof. A short ridge reads
                // distinctly at distance even at a grazing view angle.
                for n in [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z] {
                    let u = Vec3::Y.cross(n);
                    let pitch = n.abs().dot(vec3(0.228, 0., 0.47));
                    let normal = (n + Vec3::Y * pitch).normalize();
                    s.patch(8, 4, |x, y| {
                        let extent = Vec3::ONE - vec3(0.456, 0., 0.94) * y;
                        (
                            (n * 0.5 + u * (x - 0.5)) * extent + Vec3::Y * (y - 0.5),
                            normal,
                        )
                    });
                }
                s.patch(8, 1, |x, y| {
                    (vec3((x - 0.5) * 0.544, 0.5, (0.5 - y) * 0.06), Vec3::Y)
                });
            }
            Shape::Block | Shape::Course(_) => {
                let grid = match key {
                    Shape::Course(counts) => Vec3::from_array(counts.map(f32::from)),
                    _ => Vec3::ONE,
                };
                for n in [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z] {
                    let u = if n.y.abs() > 0.9 {
                        Vec3::X
                    } else {
                        Vec3::Y.cross(n)
                    };
                    let v = n.cross(u);
                    s.patch(
                        grid.dot(u.abs()) as u32,
                        grid.dot(v.abs()) as u32,
                        |x, y| (n * 0.5 + u * (x - 0.5) + v * (y - 0.5), n),
                    );
                }
                if key == Shape::Block {
                    s.arrises();
                }
            }
            Shape::Cylinder | Shape::Cone => {
                let k = if key == Shape::Cone { 0.9 } else { 0. };
                s.patch(20, 1, |x, y| {
                    let dir = radial(x * TAU);
                    (
                        dir * (1. - k * y) + Vec3::Y * (y - 0.5),
                        (dir + Vec3::Y * k).normalize(),
                    )
                });
                for sign in [-1., 1.] {
                    let r = if sign < 0. { 1. } else { 1. - k };
                    s.patch(20, 1, |x, y| {
                        (
                            radial(-sign * TAU * x) * (r * y) + Vec3::Y * 0.5 * sign,
                            Vec3::Y * sign,
                        )
                    });
                }
            }
            Shape::Gem | Shape::Sphere => {
                let n = if key == Shape::Gem { 8 } else { 32 };
                s.patch(n, n / 2 + 1, |x, y| {
                    let t = (y - 0.5) * PI;
                    let p = radial(x * TAU) * t.cos() + Vec3::Y * t.sin();
                    (p, p)
                });
            }
            Shape::Plane => s.patch(1, 1, |x, y| (vec3(x - 0.5, 0., 0.5 - y), Vec3::Y)),
            Shape::Velvet => s.patch(88, 22, |u, v| {
                let phi = u * 18. * PI + v.sin() * 0.39;
                let pull = (v - 0.36).abs().powf(1.6);
                (
                    vec3((u - 0.5) * (0.38 + 1.45 * pull), v, 0.105 * phi.sin()),
                    vec3(-0.95 * phi.cos(), 0., 0.37).normalize(),
                )
            }),
            Shape::Rose => {
                for i in 0..13 {
                    let k = i as f32 / 12.;
                    let p = |u: f32, v: f32| {
                        let t = u - 0.5;
                        let a = i as f32 * 2.4 + t * (1.6 + 0.56 * v);
                        let r =
                            (0.22 + 0.81 * k) * (0.22 + v * v * 0.86 + 0.15 * (PI * t).cos() * v);
                        let h = (0.78 - 0.55 * k) * (2.1 * v).sin() + 0.32 * v - t * t * 0.6
                            + k * 0.089 * (11. * u).sin();
                        radial(a) * r + Vec3::Y * h
                    };
                    s.patch(4, 3, |u, v| {
                        let q = p(u, v);
                        (
                            q,
                            (p(u, v + 0.001) - q)
                                .cross(p(u + 0.001, v) - q)
                                .normalize_or_zero(),
                        )
                    });
                }
            }
            Shape::Tulle => {
                let pt = |u: f32, v: f32| {
                    let x = (u - 0.5) * (0.53 + 0.174 * (v * PI).sin());
                    let z = v * 0.78 - 0.35;
                    let wave = (33. * x + 3. * (v * 6.).cos() + 17. * v).sin() * 0.043;
                    let hem = (v * PI).sin().max(0.).powf(0.43);
                    vec3(
                        x - 0.114,
                        0.001 + hem * (0.068 + wave + 0.014 * (78. * x + 5. * v).cos()),
                        -z + 0.041 * (u * 23.).cos(),
                    )
                };
                s.patch(52, 34, |u, v| {
                    let p = pt(u, v);
                    (
                        p,
                        (pt(u + 0.001, v) - p)
                            .cross(pt(u, v + 0.001) - p)
                            .normalize_or_zero(),
                    )
                });
            }
            Shape::Veil => {
                for layer in [0., 1.] {
                    let p = |u: f32, v: f32| {
                        let a = 2. * u - 1.;
                        let w = 0.069 + 0.17 * (1. - (-v * 6.).exp()) + 0.11 * v;
                        let wave = (61. * u + (v * 3.).sin() * 2.).sin()
                            + 0.37 * (107. * u - v * 4.).sin();
                        vec3(
                            a * w + (0.004 + 0.01 * v) * (23. * u + v * 5.).sin(),
                            1.696
                                - v * (1.32 - 0.64 * layer) * (1. - 0.18 * a.abs().powi(5))
                                - a * a * 0.039,
                            -0.031 - 0.16 * (1. - (-6. * v).exp()) - 0.18 * v * v - layer * 0.042
                                + 0.102 * a * a
                                + wave * (0.008 + 0.018 * v),
                        )
                    };
                    s.patch(100, 28, |u, v| {
                        let q = p(u, v);
                        (
                            q,
                            (p(u + 0.001, v) - q)
                                .cross(p(u, v + 0.001) - q)
                                .normalize_or_zero(),
                        )
                    });
                }
            }
            Shape::Setting(_, alpha)
            | Shape::Recipe(_, _, _, alpha)
            | Shape::Craft(_, alpha)
            | Shape::Moving(_, _, alpha) => {
                let asset = batch.source(key).expect("missing batch mesh");
                for part in &asset.parts {
                    if translucent(part) != alpha {
                        continue;
                    }
                    let base = s.vertices.len() as u32;
                    let style = 100. + dream_scenery::material_id(&part.material) as f32;
                    s.vertices.extend(part.vertices.iter().map(|v| Vertex {
                        position: v.position,
                        normal: v.normal,
                        uv: v.uv,
                        tint: part.color,
                        params: [part.roughness, part.metal, part.emission, style],
                    }));
                    s.indices.extend(part.indices.iter().map(|i| i + base));
                }
            }
        }
        s
    }
}

#[cfg(test)]
mod recipe_tests {
    use super::*;

    #[test]
    fn preparing_a_room_keeps_requested_hits_and_resolves_gravity_once() {
        rayon::ThreadPoolBuilder::new()
            .num_threads(2)
            .build()
            .unwrap()
            .install(|| {
                let unit = 1_f32.to_bits();
                let old = recipe("bell", 3, unit).unwrap();
                // Make the bell the oldest entry so a naive bulk insertion
                // would evict it before the room places it.
                ASSETS.with_borrow_mut(|cache| {
                    for seed in 1..RECIPE_CAPACITY as u32 {
                        remember(cache, ("tree", seed, unit), Rc::new(Asset::default()));
                    }
                });
                let gravity = 0.4_f32;
                prepare_recipes(
                    [
                        ("waterfall", 30),
                        ("bell", 3),
                        ("mirror", 0),
                        ("waterfall", 30),
                    ]
                    .into_iter(),
                    gravity,
                );
                let key = ("waterfall", 30, gravity.to_bits());
                let water = ASSETS.with_borrow(|cache| {
                    assert_eq!(cache.len(), RECIPE_CAPACITY);
                    assert_eq!(cache.iter().filter(|(k, _)| *k == key).count(), 1);
                    assert_eq!(cache.back().unwrap().0, ("mirror", 0, unit));
                    cache.iter().find(|(k, _)| *k == key).unwrap().1.clone()
                });
                assert!(Rc::ptr_eq(&old, &recipe("bell", 3, unit).unwrap()));
                let placed = Batch::default()
                    .asset_at_gravity("waterfall", 30, Mat4::IDENTITY, gravity)
                    .unwrap();
                assert!(Rc::ptr_eq(&placed, &water));
                let direct = dream_scenery::with_gravity("waterfall", 30, gravity).unwrap();
                assert_eq!(water.boxes, direct.boxes);
                assert_eq!(water.parts.len(), direct.parts.len());
                for (a, b) in water.parts.iter().zip(&direct.parts) {
                    assert_eq!(a.indices, b.indices);
                    assert!(
                        a.vertices
                            .iter()
                            .map(|v| v.position)
                            .eq(b.vertices.iter().map(|v| v.position))
                    );
                }
            });
    }
}
