//! Room construction is also the collision plan. Cosmetic trim and overhead
//! lights are batched separately from structural extents.
use crate::{
    data::{ASSETS, Cut, Dream, Mood, Prop, xz},
    geometry::*,
    moulding::Moulding,
    navigation::{Solid, StairLink},
    scenery_edit::{Access, Registry},
    stage::LightPoint,
};
use glam::{Mat4, Quat, Vec2, Vec3, vec2, vec3};
#[path = "breach.rs"]
pub(crate) mod breach;
use breach::Mount;
#[path = "chairs.rs"]
pub(crate) mod chairs;
#[path = "dream_stage.rs"]
mod dream_stage;
#[path = "finishing.rs"]
mod finishing;
#[path = "interiors.rs"]
mod interiors;
#[path = "ivories.rs"]
mod ivories;
#[path = "meridian.rs"]
mod meridian;
#[path = "service.rs"]
pub(crate) mod service;
#[path = "spots.rs"]
pub(crate) mod spots;
#[path = "terrace.rs"]
mod terrace;
#[path = "upstairs.rs"]
mod upstairs;
use std::{
    cell::RefCell,
    collections::VecDeque,
    f32::consts::{FRAC_PI_2, PI, TAU},
    io,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

const CRAFT_CACHE_ENTRIES: usize = 48;
const CRAFT_CACHE_BYTES: usize = 16 * 1024 * 1024;
/// Ceiling cross-beam Z lines spaced so all three chandeliers (-4.0, 2.1, 5.15, or
/// 7.7 under the inverted ballroom) hang dead-centre from their own gilded coffer
/// rosettes instead of piercing beams.
const COFFER_ROWS: [f32; 7] = [-7.9, -5.8, -2.2, 0.3, 3.9, 6.4, 9.0];

struct SliceEq<'a>(&'a [u8]);
impl io::Write for SliceEq<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.0.starts_with(buf) {
            self.0 = &self.0[buf.len()..];
            Ok(buf.len())
        } else {
            Err(io::ErrorKind::InvalidData.into())
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct CraftEntry {
    design: dream_scenery::design::Design,
    json: Box<[u8]>,
    root: [u32; 16],
    mesh: Rc<dream_scenery::Asset>,
    solids: Rc<[Solid]>,
    bytes: usize,
}

#[derive(Default)]
struct CraftCacheInner {
    entries: VecDeque<CraftEntry>,
    bytes: usize,
    #[cfg(test)]
    hits: u64,
    #[cfg(test)]
    misses: u64,
}

impl CraftCacheInner {
    fn same_design(entry: &CraftEntry, design: &dream_scenery::design::Design) -> bool {
        // PartialEq rejects NaN/Inf against validated finite entries without
        // allocating; streaming JSON equality distinguishes -0.0 vs +0.0
        // without duplicating Shape or Material enum mappings.
        if entry.design != *design {
            return false;
        }
        let mut eq = SliceEq(&entry.json);
        serde_json::to_writer(&mut eq, design).is_ok() && eq.0.is_empty()
    }

    fn get(
        &mut self,
        design: &dream_scenery::design::Design,
        root: [u32; 16],
    ) -> Option<(Rc<dream_scenery::Asset>, Rc<[Solid]>)> {
        let pos = self
            .entries
            .iter()
            .rposition(|e| e.root == root && Self::same_design(e, design))?;
        if pos + 1 < self.entries.len()
            && let Some(entry) = self.entries.remove(pos)
        {
            self.entries.push_back(entry);
        }
        #[cfg(test)]
        {
            self.hits += 1;
        }
        let hit = self.entries.back()?;
        Some((Rc::clone(&hit.mesh), Rc::clone(&hit.solids)))
    }

    fn insert(
        &mut self,
        design: &dream_scenery::design::Design,
        root: [u32; 16],
        mesh: Rc<dream_scenery::Asset>,
        solids: Rc<[Solid]>,
    ) {
        let Ok(json) = serde_json::to_vec(design) else {
            return;
        };
        let json = json.into_boxed_slice();
        let bytes = mesh.bytes()
            + solids.len() * std::mem::size_of::<Solid>()
            + json.len() * 2
            + std::mem::size_of::<CraftEntry>();
        if bytes > CRAFT_CACHE_BYTES {
            return;
        }
        while self.entries.len() >= CRAFT_CACHE_ENTRIES || self.bytes + bytes > CRAFT_CACHE_BYTES {
            let Some(old) = self.entries.pop_front() else {
                break;
            };
            self.bytes = self.bytes.saturating_sub(old.bytes);
        }
        self.bytes += bytes;
        self.entries.push_back(CraftEntry {
            design: design.clone(),
            json,
            root,
            mesh,
            solids,
            bytes,
        });
    }
}

/// Bounded per-world cache for stationary custom craft meshes and collisions.
#[derive(Default, Clone)]
pub(crate) struct CraftCache(Rc<RefCell<CraftCacheInner>>);

impl CraftCache {
    pub(crate) fn instance(
        &self,
        design: &dream_scenery::design::Design,
        root: Mat4,
    ) -> Result<(Rc<dream_scenery::Asset>, Rc<[Solid]>), &'static str> {
        if !root.is_finite() {
            return Err("Invalid transform");
        }
        let key = root.to_cols_array().map(f32::to_bits);
        if let Some(hit) = self.0.borrow_mut().get(design, key) {
            return Ok(hit);
        }
        #[cfg(test)]
        {
            self.0.borrow_mut().misses += 1;
        }
        let (mesh, bounds) = design.instance(dream_scenery::Detail::Near, root)?;
        let mesh = Rc::new(mesh);
        let solids: Rc<[Solid]> = Hotel::design_solids(bounds).collect();
        self.0
            .borrow_mut()
            .insert(design, key, Rc::clone(&mesh), Rc::clone(&solids));
        Ok((mesh, solids))
    }

    #[cfg(test)]
    pub(crate) fn stats(&self) -> (u64, u64, usize, usize) {
        let inner = self.0.borrow();
        (inner.hits, inner.misses, inner.entries.len(), inner.bytes)
    }
}

#[path = "fixturecast.rs"]
mod fixturecast;
pub(crate) use fixturecast::{SurfaceHit, SurfaceOwner};

// Oil paint on the panelling. The silk inside each frame is dyed to match.
const INK: Paint = Paint::new(0x8a94ab, 0.46, 0., 0., 14.);
const JADE: Paint = Paint::new(0x93ad98, 0.46, 0., 0., 14.);
const PLUM: Paint = Paint::new(0xb98a85, 0.46, 0., 0., 14.);
const CREAM: Paint = Paint::new(0xc9b48f, 0.52, 0., 0., 14.);
const LIMESTONE: Paint = Paint::new(0xb3a48c, 0.78, 0., 0., 2.);
const WHITEWARE: Paint = Paint::new(0xd9d6c6, 0.17, 0., 0., 19.);
const BOTTLE_GLAZE: Paint = Paint::new(0x1d4438, 0.15, 0., 0., 14.);
const MAJOLICA: Paint = Paint::new(0x5a9a76, 0.16, 0., 0., 19.);
const OXBLOOD: Paint = Paint::new(0x6e2620, 0.18, 0., 0., 19.);

/// What the face of a wall looks out on decides how it is finished.
#[derive(Clone, Copy)]
enum Room {
    Salon,
    /// Glazed brick up to this height, then limewash.
    Service(Paint, f32, Paint),
    Terrace,
}
impl Room {
    fn beyond(p: Vec3) -> Self {
        if p.z < -8. {
            Self::Terrace
        } else if p.z > 9. {
            Self::Service(OXBLOOD, 1.46, SOOTY)
        } else if p.x < -10. {
            Self::Service(WHITEWARE, 2.34, PLASTER)
        } else {
            Self::Salon
        }
    }
}
/// What a stretch of wall meets at the top.
#[derive(Clone, Copy, PartialEq)]
enum Crown {
    Ceiling,
    /// More wall, so nothing may run across the join.
    Wall,
    /// Nothing. A screen shows its edges and wears a frame of its own.
    Air,
}
/// A fluorescent tube, greenish white, or grey at the end of its life.
fn tube(power: f32) -> Paint {
    Paint::new(0xe9f5ee, 0.3, 0., 6. * power, 4.)
}
/// Silk a few shades deeper than the woodwork around it.
fn damask(wood: Paint) -> Paint {
    let [r, g, b, a] = wood.0;
    let grey = 0.3 * r + 0.55 * g + 0.15 * b;
    let dye = |c: f32| (grey + (c - grey) * 2.1).clamp(0.08, 1.) * 0.92;
    Paint([dye(r), dye(g), dye(b), a], [0.5, 0., 0., 15.])
}
/// Frosted glass with a lamp behind it.
const ALABASTER: Paint = Paint::new(0xffe1b0, 0.34, 0.08, 0.55, 4.);
/// Lamplight for a room people dress for, and for one they work in.
const WARM: Vec3 = vec3(1., 0.60, 0.33);
const COLD: Vec3 = vec3(1., 0.89, 0.76);
const DISTEMPER: Paint = Paint::new(0xcfd6dc, 0.8, 0., 0., 16.);
const PLASTER: Paint = Paint::new(0xded3bd, 0.8, 0., 0., 16.);
const SOOTY: Paint = Paint::new(0xa89d87, 0.8, 0., 0., 16.);
const PORPHYRY: Paint = Paint::new(0x8a4a48, 0.22, 0., 0., 17.);
const SILK: Paint = Paint::new(0x882944, 0.53, 0.07, 0., 3.);
pub const SIGNS: [&str; 9] = [
    "GARDEN",
    "KITCHEN",
    "SUITES",
    "GARAGE",
    "BALLROOM",
    "SUITE 301",
    "SUITE 302",
    "SUITE 303",
    "SUITE 304",
];
const CARS_PER_SIDE: u32 = 3;
/// Where the suite doors stand along the east wall.
const SUITES: [f32; 4] = [-5.75, -1.75, 2.25, 6.25];
pub const TABLES: [Vec2; 4] = [
    vec2(-6.55, -4.85),
    vec2(-6.55, 5.6),
    vec2(6.55, -4.85),
    vec2(6.55, 5.6),
];
static REV: AtomicU64 = AtomicU64::new(1);

/// The terrace under the open sky, to the outer edge of its paving: west,
/// north, east and the wall of the ballroom.
const DECK: [f32; 4] = [-24., -17., 24., -8.05];

#[derive(Default, Clone)]
pub struct Hotel {
    pub bounds: Option<[f32; 4]>,
    pub site: Option<dream_scenery::vista::Site>,
    pub uncovered: Option<[f32; 4]>,
    pub traces: Vec<crate::evidence::Trace>,
    pub fabrics: Vec<(Vec3, f32, f32)>,
    // Cloth from a placed prop travels with its owner across room rebuilds.
    pub(crate) fabric_props: std::collections::BTreeMap<usize, std::sync::Arc<()>>,
    pub room: Batch,
    pub fixtures: Registry,
    pub(crate) chairs: chairs::Chairs,
    pub(crate) service: service::Service,
    pub(crate) spots: spots::Spots,
    // Instance motion invalidates aim and culling, not the lamp bake.
    pub(crate) layout: Option<u64>,
    pub(crate) walls: breach::Walls,
    pub(crate) partition_closed: bool,
    pub solids: Vec<Solid>,
    pub stairs: Vec<StairLink>,
    pub portals: Vec<crate::portal::Pair>,
    // One range per Mood::props entry, including empty ranges for loose bodies.
    pub prop_solids: Vec<std::ops::Range<usize>>,
    pub(super) collision_root: Mat4,
    pub(crate) crafts: CraftCache,
    surfaces: fixturecast::Surfaces,
    pub revision: u64,
    pub(crate) lamps_revision: u64,
    pub bulbs: Vec<LightPoint>,
    pub lamps: Vec<crate::stage::Lamp>,
    pub stands: Vec<Prop>,
    pub loose: Vec<Prop>,
    pub dragons: Vec<crate::dragon::Flight>,
    pub fountains: Vec<Vec2>,
    pub seed: u32,
    pub gravity: f32,
}
impl Hotel {
    /// Custom sets get an exterior even when the builder only supplied the
    /// navigation rectangle. An explicit footprint can reserve extra space.
    pub fn footprint_site(&self) -> dream_scenery::vista::Site {
        self.site.unwrap_or_else(|| {
            let [x, z, r, b] = self.bounds.unwrap_or([-24., -17., 24., 17.]);
            let (lo, hi) = (vec2(x, z), vec2(r, b));
            dream_scenery::vista::Site::new((lo + hi) * 0.5, (hi - lo) * 0.5, 3.)
        })
    }
    fn instances_changed(&mut self) {
        let old = self.revision;
        self.layout.get_or_insert(old);
        self.revision = REV.fetch_add(1, Ordering::Relaxed);
        self.advance_surface_revision(old, self.revision);
        if self.chairs.still() && self.service.still() {
            self.layout = None;
        }
    }
    pub(super) fn lamps_changed(&mut self) {
        self.lamps_revision = REV.fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(test)]
    pub fn new(d: &Dream, w: &Mood) -> Self {
        Self::new_with(d, w, CraftCache::default())
    }
    pub(crate) fn portals_intact(&self) -> bool {
        self.bounds.is_none()
            && self.uncovered == Some(DECK)
            && self.walls.is_intact()
            && self.fixtures.all.iter().all(|f| {
                !matches!(f.kind, "wall" | "ceiling" | "facade")
                    || (!f.hidden() && f.transform.abs_diff_eq(Mat4::IDENTITY, 1e-4))
            })
    }
    pub(super) fn new_with(d: &Dream, w: &Mood, crafts: CraftCache) -> Self {
        let mut h = Self {
            seed: d.seed,
            uncovered: Some(DECK),
            spots: spots::HOTEL,
            gravity: w.gravity,
            fixtures: Registry::new(&w.fixes),
            walls: breach::Walls::new(&w.breaches),
            partition_closed: w.cuts.is_empty(),
            crafts,
            revision: REV.fetch_add(1, Ordering::Relaxed),
            ..Self::default()
        };
        h.site = Some(dream_scenery::vista::Site::new(
            Vec2::ZERO,
            vec2(24., 17.),
            11.85,
        ));
        h.ballroom(w.environment.mezzanine);
        if w.environment.mezzanine {
            crate::mezzanine::build(&mut h);
        }
        h.apply_party_chair_pulls();
        h.wings(w.balcony, w.environment.mezzanine);
        h.dress(d);
        h.partition(&w.cuts);
        for s in &d.screens {
            let (mut x, mut z, mut depth) = (s.x, s.z, s.depth);
            // The south half of each wing keeps a way open to the foot of its stairs.
            if z > 0. {
                x = x.signum() * x.abs().max(14.);
            }
            // Keep kitchen partition screens clear of the north and south marble buffet counters
            // (x in [-19.05, -12.95], |z| in [4.54, 6.26]).
            if x < -12.75 {
                let limit = 4.48;
                let lo = (z - depth * 0.5).max(-limit);
                let hi = (z + depth * 0.5).min(limit);
                if hi > lo + 0.4 {
                    z = (lo + hi) * 0.5;
                    depth = hi - lo;
                }
            }
            h.panel(
                x,
                z,
                depth,
                3.05,
                if s.x < 0. { JADE } else { PLUM },
                Mount::Screen,
            );
        }
        for p in &w.props {
            h.prop(p);
        }
        // The inverted ballroom opens where the gallery and its stairs stand.
        if !w.environment.mezzanine {
            h.upstairs();
        }
        h
    }
    /// Axis-aligned slab. y is the finished walking surface, not the centre.
    pub fn deck(&mut self, x: f32, y: f32, z: f32, width: f32, thickness: f32, depth: f32) {
        let size = vec3(width, thickness, depth);
        assert!(size.min_element() > 0. && y > 0.);
        let slab = Solid::new(vec3(x, y - thickness * 0.5, z), size).as_deck();
        self.room.block(slab.center, slab.size, IVORY);
        self.solids.push(slab);
    }

    /// Straight flight from first riser to landing edge. Keep 36 cm clear
    /// before the first riser. Build switchbacks as flights plus a deck.
    pub fn staircase(&mut self, from: Vec3, to: Vec3, width: f32) {
        let delta = to - from;
        assert!(delta.y > 0. && width >= 0.7 && (delta.x == 0. || delta.z == 0.));
        let steps = (delta.y / 0.20).ceil() as usize;
        let stride = delta / steps as f32;
        let run = vec3(stride.x, 0., stride.z);
        assert!(
            run.length() >= 0.22,
            "Stair treads need at least 22 cm of run"
        );
        let across = run.normalize().cross(Vec3::Y).abs() * width;
        let size = across + run.abs();
        for i in 1..=steps {
            let edge = from + stride * i as f32;
            let p = edge - run * 0.5;
            self.deck(p.x, p.y, p.z, size.x, stride.y, size.z);
            // Flush brass strip inset into the leading riser.
            self.room.block(
                edge - run - Vec3::Y * 0.032,
                across * 0.96 + run.normalize().abs() * 0.004 + Vec3::Y * 0.018,
                GOLD,
            );
        }
        self.stairs.push(StairLink {
            bottom: from,
            top: to,
            width,
        });
    }

    fn solid(&mut self, x: f32, z: f32, w: f32, h: f32, d: f32) {
        self.collider(Mat4::IDENTITY, vec3(x, h * 0.5, z), vec3(w, h, d));
    }
    fn block(&mut self, center: Vec3, size: Vec3, paint: Paint) {
        self.room.block(center, size, paint);
        self.collider(Mat4::IDENTITY, center, size);
    }
    // Compose placement and edit before taking the axis-aligned extent.
    // AABB(AABB(chair rotated 45°) rotated -45°) nearly doubles its size.
    fn collider(&mut self, local: Mat4, center: Vec3, size: Vec3) {
        self.solids
            .push(Self::placed_box(self.collision_root * local, center, size));
    }
    pub(crate) fn placed_box(m: Mat4, center: Vec3, size: Vec3) -> Solid {
        let extent = m.x_axis.truncate().abs() * size.x
            + m.y_axis.truncate().abs() * size.y
            + m.z_axis.truncate().abs() * size.z;
        Solid::new(m.transform_point3(center), extent)
    }
    fn asset(&mut self, kind: &'static str, seed: u32, root: Mat4) -> bool {
        let Some(asset) = self.room.asset_at_gravity(kind, seed, root, self.gravity) else {
            return false;
        };
        self.surfaces.catalog(kind, seed, &asset);
        for [x, y, z, w, h, d] in asset.boxes.iter().copied() {
            if kind == "table" {
                let m = self.collision_root * root;
                let scale = m
                    .x_axis
                    .truncate()
                    .length()
                    .min(m.z_axis.truncate().length());
                // Match the visual circular tablecloth rim (furniture::base / service.rs).
                let radius = (w.min(d) * 0.5 - 0.026).max(0.05) * scale;
                self.solids
                    .push(Self::placed_box(m, vec3(x, y, z), vec3(w, h, d)).with_radius(radius));
            } else {
                self.collider(root, vec3(x, y, z), vec3(w, h, d));
            }
        }
        true
    }
    fn lamp(&mut self, at: Vec3, intensity: Vec3, axis: Vec3, radius: f32, core: f32) {
        self.lamps.push(crate::stage::Lamp {
            at,
            intensity,
            axis,
            radius,
            core,
            flame: false,
        });
    }
    fn light(&mut self, p: Vec3, scale: f32) {
        self.wash(p, scale, Vec3::ZERO);
    }
    fn wash(&mut self, p: Vec3, scale: f32, axis: Vec3) {
        self.shine(p, scale, axis, WARM);
    }
    fn shine(&mut self, p: Vec3, scale: f32, axis: Vec3, hue: Vec3) {
        let emission = hue * (scale * scale * 0.48);
        self.lamp(p, emission, axis, 2.15 + scale * 1.58, 0.58);
        // The air and the lens deepen a colour that the lamp itself has.
        let halo = 0.47 * hue.powf(1.7);
        self.bulbs
            .push(LightPoint::new(p, halo * scale, 0.82 * scale));
        self.bulbs.push(LightPoint::new(p, halo, 0.22 * scale));
    }
    fn sign(&mut self, id: usize, p: Vec3, yaw: f32, width: f32) {
        let root = at(p, yaw);
        self.room.put(
            Shape::Block,
            root * transform(
                vec3(0., 0., -0.024),
                vec3(width + 0.012, width * 0.168 + 0.012, 0.04),
                Quat::IDENTITY,
            ),
            GOLD,
        );
        self.room.put(
            Shape::Plane,
            root * transform(
                Vec3::ZERO,
                vec3(width, 1., width * 0.168),
                Quat::from_rotation_x(FRAC_PI_2),
            ),
            Paint::new(0xc89a56, 0.35, 0.9, 0., 40. + id as f32),
        );
    }
    fn panel(&mut self, x: f32, z: f32, width: f32, h: f32, color: Paint, mount: Mount<'_>) {
        let side = mount.side();
        let access = if x.abs() >= 23.94 || z.abs() >= 16.94 {
            Access::Finish
        } else {
            Access::Removable
        };
        self.fixture(
            if access == Access::Finish {
                "facade"
            } else {
                "wall"
            },
            vec3(x, 0., z),
            access,
            |hse| {
                let base = vec3(x, 0., z);
                let opening = if access == Access::Removable {
                    hse.fracture(base, vec3(width, h, 0.32), color, mount)
                } else {
                    None
                };
                if opening.is_none() {
                    let size = if side {
                        vec3(0.32, h, width)
                    } else {
                        vec3(width, h, 0.32)
                    };
                    hse.block(base + Vec3::Y * (h * 0.5), size, color);
                }
                let crown = match mount {
                    Mount::Screen => Crown::Air,
                    Mount::Front if h < 4. => Crown::Wall,
                    _ => Crown::Ceiling,
                };
                hse.wall_detail(base, vec2(width, h), side, color, crown, opening.as_ref());
            },
        );
    }
    fn lintel(&mut self, base: Vec3, width: f32, h: f32, side: bool, color: Paint) {
        let size = if side {
            vec3(0.32, h, width)
        } else {
            vec3(width, h, 0.32)
        };
        self.block(base + Vec3::Y * (h * 0.5), size, color);
        self.wall_detail(base, vec2(width, h), side, color, Crown::Ceiling, None);
    }
    fn wall_detail(
        &mut self,
        base: Vec3,
        size: Vec2,
        side: bool,
        color: Paint,
        crown: Crown,
        opening: Option<&breach::Section>,
    ) {
        let (width, h) = (size.x, size.y);
        let orient = |a, b, c| if side { vec3(c, b, a) } else { vec3(a, b, c) };
        let pieces = |p: Vec3, size: Vec3, piece: &mut dyn FnMut(Vec3, Vec3)| {
            if let Some(section) = opening {
                section.trim(p, size, piece);
            } else {
                piece(p, size);
            }
        };
        // The wall over an opening starts above the dado.
        let lintel = base.y > 0.;
        let count = (width / 1.54).round().max(1.) as usize;
        let span = width / count as f32;
        if crown == Crown::Air {
            for (p, size) in [
                (vec3(-0.5 * width, 0.5 * h, 0.), vec3(0.09, h, 0.40)),
                (vec3(0.5 * width, 0.5 * h, 0.), vec3(0.09, h, 0.40)),
                (vec3(0., h + 0.02, 0.), vec3(width + 0.17, 0.07, 0.46)),
            ] {
                pieces(p, size, &mut |q, s| {
                    self.room
                        .block(base + orient(q.x, q.y, q.z), orient(s.x, s.y, s.z), TIMBER);
                });
            }
        }
        for face in [-1., 1.] {
            let out = orient(0., 0., face);
            // A stick of moulding from u to v, with its outer edge towards `up`.
            let mut mould = |part, p: Vec3, size: Vec3, up: Vec3, depth: f32, paint| {
                pieces(p, size, &mut |q, s| {
                    let upright = up.x != 0.;
                    let (long, thick) = if upright { (s.y, s.x) } else { (s.x, s.y) };
                    let along = if upright { Vec3::Y } else { orient(1., 0., 0.) };
                    self.room.put(
                        Shape::Joinery(part),
                        Mat4::from_cols(
                            (along * long).extend(0.),
                            (orient(up.x, up.y, 0.) * thick).extend(0.),
                            (out * depth).extend(0.),
                            (base + orient(q.x, q.y, face * 0.159)).extend(1.),
                        ),
                        paint,
                    );
                });
            };
            // The back of a kitchen screen is what the ballroom sees through the
            // arch, so it is dressed for the guests.
            let on_show = crown == Crown::Air && base.x < -10. && out.x > 0.5;
            let look = if on_show {
                Room::Service(MAJOLICA, h - 0.25, PLASTER)
            } else {
                Room::beyond(base + out * 0.3)
            };
            let mut run = |part, y: f32, thick: f32, depth, paint| {
                // Twelve dentils to a stick, so cut the row into bays.
                let bays = if part == Moulding::Dentils { count } else { 1 };
                let long = width / bays as f32;
                for j in 0..bays {
                    mould(
                        part,
                        vec3((j as f32 + 0.5) * long - width * 0.5, y, 0.),
                        vec3(long, thick, 0.),
                        Vec3::Y,
                        depth,
                        paint,
                    );
                }
            };
            // Panels as bottom, top, stick width and filling.
            let east_suites =
                base.x > 23. && matches!(look, Room::Salon) && side && face < 0. && !lintel;
            // Clear wall stretches between the four suite doors on the east corridor wall
            // (door centres at u = z - 0.5: -6.25, -2.25, 1.75, 5.75; jambs + cornice span +-0.78).
            const SUITE_BAYS: [(f32, f32); 5] = [
                (-8.50, -7.03),
                (-5.47, -3.03),
                (-1.47, 0.97),
                (2.53, 4.97),
                (6.53, 8.50),
            ];
            let mut frames: Vec<(f32, f32, f32, Option<Paint>)> = vec![];
            match look {
                Room::Salon => {
                    let head = if crown == Crown::Ceiling {
                        run(Moulding::Cornice, h - 0.15, 0.30, 0.20, CREAM);
                        run(Moulding::Dentils, h - 0.35, 0.062, 0.038, CREAM);
                        run(Moulding::Frame, h - 0.415, 0.052, 0.030, GOLD);
                        h - 0.56
                    } else {
                        h - 0.14
                    };
                    if lintel {
                        frames.push((0.14, head, 0.034, None));
                    } else {
                        if east_suites {
                            for (a, b) in SUITE_BAYS {
                                let mid = (a + b) * 0.5;
                                let len = b - a;
                                mould(Moulding::Skirting, vec3(mid, 0.135, 0.), vec3(len, 0.27, 0.), Vec3::Y, 0.062, TIMBER);
                                mould(Moulding::Rail, vec3(mid, 0.985, 0.), vec3(len, 0.135, 0.), Vec3::Y, 0.068, TIMBER);
                            }
                        } else {
                            run(Moulding::Skirting, 0.135, 0.27, 0.062, TIMBER);
                            run(Moulding::Rail, 0.985, 0.135, 0.068, TIMBER);
                        }
                        frames.push((0.345, 0.835, 0.034, None));
                        // Tall rooms carry a second, shallow panel above eye level.
                        let top = if h > 4. { 3.30 } else { head };
                        frames.push((1.155, top, 0.048, Some(damask(color))));
                        if h > 4. {
                            frames.push((3.46, head, 0.034, None));
                        }
                    }
                }
                Room::Service(glaze, top, _) => {
                    if !lintel {
                        run(Moulding::Skirting, 0.10, 0.20, 0.045, glaze);
                        run(Moulding::Rail, top + 0.05, 0.10, 0.036, BOTTLE_GLAZE);
                    }
                    if crown == Crown::Ceiling {
                        run(Moulding::Rail, h - 0.10, 0.16, 0.07, CREAM);
                    }
                }
                Room::Terrace => {
                    if !lintel {
                        run(Moulding::Skirting, 0.20, 0.40, 0.085, LIMESTONE);
                    }
                    if crown == Crown::Ceiling {
                        run(Moulding::Cornice, h - 0.17, 0.34, 0.24, LIMESTONE);
                    }
                }
            }
            for &(low, high, stick, _) in &frames {
                let mid = (low + high) * 0.5;
                if east_suites && low < 3.4 {
                    for (a, b) in SUITE_BAYS {
                        let u = (a + b) * 0.5;
                        let half = (b - a) * 0.5 - 0.095;
                        for s in [-1., 1.] {
                            mould(
                                Moulding::Frame,
                                vec3(u + s * half, mid, 0.),
                                vec3(stick, high - low, 0.),
                                Vec3::X * s,
                                stick * 0.62,
                                GOLD,
                            );
                            mould(
                                Moulding::Frame,
                                vec3(u, mid + s * (high - low) * 0.5, 0.),
                                vec3(half * 2., stick, 0.),
                                Vec3::Y * s,
                                stick * 0.62,
                                GOLD,
                            );
                        }
                    }
                } else {
                    for j in 0..count {
                        let u = (j as f32 + 0.5) * span - width * 0.5;
                        let half = span * 0.5 - 0.088;
                        for s in [-1., 1.] {
                            mould(
                                Moulding::Frame,
                                vec3(u + s * half, mid, 0.),
                                vec3(stick, high - low, 0.),
                                Vec3::X * s,
                                stick * 0.62,
                                GOLD,
                            );
                            mould(
                                Moulding::Frame,
                                vec3(u, mid + s * (high - low) * 0.5, 0.),
                                vec3(half * 2., stick, 0.),
                                Vec3::Y * s,
                                stick * 0.62,
                                GOLD,
                            );
                        }
                    }
                }
            }
            let mut slab = |p: Vec3, size: Vec3, paint| {
                pieces(p + Vec3::Z * (0.160 * face), size, &mut |q, s| {
                    self.room
                        .block(base + orient(q.x, q.y, q.z), orient(s.x, s.y, s.z), paint);
                });
            };
            match look {
                Room::Service(glaze, top, wash) => {
                    let mut low = 0.;
                    if !lintel {
                        let mid = (0.19 + top) * 0.5;
                        slab(vec3(0., mid, 0.), vec3(width, top - 0.19, 0.022), glaze);
                        low = top + 0.05;
                    }
                    let high = if crown == Crown::Ceiling { h - 0.10 } else { h };
                    slab(
                        vec3(0., (low + high) * 0.5, 0.),
                        vec3(width, high - low, 0.010),
                        wash,
                    );
                }
                Room::Terrace => {
                    // Rusticated courses, broken like brickwork.
                    let low = if lintel { 0. } else { 0.40 };
                    let high = if crown == Crown::Ceiling { h - 0.34 } else { h };
                    let rows = ((high - low) / 0.42).round();
                    let tall = (high - low) / rows;
                    for row in 0..rows as usize {
                        let lean = (row % 2) as f32 * 0.5;
                        for j in 0..=count {
                            let a = ((j as f32 - lean) * span - width * 0.5).max(-width * 0.5);
                            let b = ((j as f32 + 1. - lean) * span - width * 0.5).min(width * 0.5);
                            if b - a > 0.05 {
                                slab(
                                    vec3((a + b) * 0.5, low + (row as f32 + 0.5) * tall, 0.),
                                    vec3(b - a - 0.012, tall - 0.012, 0.075),
                                    LIMESTONE,
                                );
                            }
                        }
                    }
                }
                Room::Salon => {}
            }
            for &(low, high, _, fill) in &frames {
                let Some(silk) = fill else { continue };
                let mid = (low + high) * 0.5;
                if east_suites && low < 3.4 {
                    for (a, b) in SUITE_BAYS {
                        slab(
                            vec3((a + b) * 0.5, mid, 0.),
                            vec3(b - a - 0.19, high - low, 0.014),
                            silk,
                        );
                    }
                } else {
                    for j in 0..count {
                        let u = (j as f32 + 0.5) * span - width * 0.5;
                        slab(vec3(u, mid, 0.), vec3(span - 0.18, high - low, 0.014), silk);
                    }
                }
            }
            if east_suites {
                let yaw = FRAC_PI_2 * face;
                for (i, (a, b)) in SUITE_BAYS.into_iter().enumerate() {
                    let u = (a + b) * 0.5;
                    let at_bay = base + orient(u, 0., 0.17 * face);
                    if i == 2 || i == 3 {
                        // Frame the hall console painting and arched mirror squarely in their bays.
                        let kind = if i == 2 { 0 } else { 3 };
                        self.room.asset("picture", kind, at(at_bay, yaw));
                    } else {
                        let bulb = at_bay + orient(0., 2.13, 0.087 * face);
                        self.room.asset("sconce", 1, at(at_bay + Vec3::Y * 1.80, yaw));
                        self.wash(
                            bulb + orient(0., 0., 0.255 * face),
                            1.45,
                            orient(0., 0., face) * 0.42,
                        );
                    }
                }
            } else {
                for j in 0..count {
                    let u = (j as f32 + 0.5) * span - width * 0.5;
                    let b = base + orient(u, 0., 0.17 * face);
                    let door = b.x > 23. && SUITES.iter().any(|z| (z - b.z).abs() < 1.3);
                    // Keep sconces and pictures clear of the ballroom columns and garland posts.
                    let column = side
                        && b.x.abs() > 9.5
                        && b.x.abs() < 10.5
                        && [-4.1, 4.1].iter().any(|&z| (z - b.z).abs() < 0.72);
                    let post = !side && (b.z - 9.).abs() < 0.3 && b.x.abs() < 4.3;
                    let (y, size) = if on_show {
                        (1.63, vec2(1.31, 1.66))
                    } else {
                        (2.09, vec2(0.35, 0.74))
                    };
                    let held = opening.is_none_or(|section| section.supports(vec2(u, y), size));
                    if lintel || door || column || post || width < 1.25 || !held {
                        continue;
                    }
                    let yaw = if side {
                        FRAC_PI_2 * face
                    } else if face < 0. {
                        PI
                    } else {
                        0.
                    };
                    if on_show {
                        self.room.asset("plate rack", j as u32, at(b, yaw));
                        let tube = b + orient(0., 2.40, 0.30 * face);
                        self.bulbs
                            .push(LightPoint::new(tube, 0.47 * WARM.powf(1.7), 0.26));
                        // Far enough out not to bleach the plates, and to reach the tiles.
                        self.lamp(
                            tube + orient(0., -0.06, 0.38 * face),
                            WARM * 0.90,
                            orient(0., -0.40, -0.22 * face),
                            4.6,
                            0.58,
                        );
                    } else if j % 2 == 1 {
                        if matches!(look, Room::Salon) {
                            // No picture hangs twice on one wall, or opposite itself.
                            let hung = (b.x * 0.7 + b.z * 1.9 + 60.) as u32;
                            self.room.asset("picture", hung % 8, at(b, yaw));
                        }
                    } else if !matches!(look, Room::Service(..)) {
                        let bulb = b + orient(0., 2.13, 0.087 * face);
                        self.room.asset("sconce", 1, at(b + Vec3::Y * 1.80, yaw));
                        // Pull ballroom sconce lamps slightly clear of the damask so the
                        // silk behind them does not clip white while warm light reaches
                        // the dado rail, chairs, piano corner and marble floor below.
                        if matches!(look, Room::Salon) && b.x.abs() < 10.5 && b.z < 9.2 {
                            let p = bulb + orient(0., -0.06, 0.38 * face);
                            self.lamp(p, WARM * 1.60, orient(0., -0.26, 0.38 * face), 6.8, 0.72);
                            let halo = 0.47 * WARM.powf(1.7);
                            let glow = bulb + orient(0., 0., 0.14 * face);
                            self.bulbs.push(LightPoint::new(glow, halo * 0.72, 0.62));
                            self.bulbs.push(LightPoint::new(glow, halo * 0.85, 0.18));
                        } else {
                            self.wash(
                                bulb + orient(0., 0., 0.255 * face),
                                1.45,
                                orient(0., 0., face) * 0.42,
                            );
                        }
                    }
                }
            }
        }
    }
    fn arch(&mut self, x: f32, z: f32, r: f32, h: f32, rise: f32, side: bool) {
        let p = |u: f32, y: f32| {
            if side {
                vec3(x, y, z + u)
            } else {
                vec3(x + u, y, z)
            }
        };
        for s in [-1., 1.] {
            self.block(p(s * r, h * 0.5), vec3(0.32, h, 0.32), TIMBER);
            for y in [0.16, h - 0.14] {
                self.room.block(p(s * r, y), vec3(0.38, 0.21, 0.38), GOLD);
            }
        }
        for j in 0..40 {
            let q = |i: usize| {
                let a = i as f32 * PI / 40.;
                p(r * a.cos(), h + rise * a.sin())
            };
            self.room.rod(q(j), q(j + 1), 0.084, GOLD);
        }
    }
    /// Close the triangular spandrels between a curved arch and its flat lintel
    /// with a full-wall-depth curved gold archivolt so no sky, adjoining room or
    /// stepped edges show around the curve.
    #[allow(clippy::too_many_arguments)]
    fn spandrel(
        &mut self,
        x: f32,
        z: f32,
        r: f32,
        h: f32,
        rise: f32,
        top: f32,
        side: bool,
        color: Paint,
    ) {
        let orient = |u: f32, y: f32, t: f32| {
            if side {
                vec3(x + t, y, z + u)
            } else {
                vec3(x + u, y, z + t)
            }
        };
        let dims = |w: f32, hh: f32, d: f32| if side { vec3(d, hh, w) } else { vec3(w, hh, d) };
        // Full-depth curved gold archivolt spanning the 0.32 m wall thickness and seating
        // cleanly onto the 0.38 m gold springer capitals.
        let segments = 48usize;
        for j in 0..segments {
            let a0 = j as f32 * PI / segments as f32;
            let a1 = (j + 1) as f32 * PI / segments as f32;
            let (u0, y0) = (r * a0.cos(), h + rise * a0.sin());
            let (u1, y1) = (r * a1.cos(), h + rise * a1.sin());
            let (du, dy) = (u1 - u0, y1 - y0);
            let len = du.hypot(dy) + 0.018;
            let center = orient((u0 + u1) * 0.5, (y0 + y1) * 0.5, 0.);
            let rot = if side {
                Quat::from_rotation_x((-dy).atan2(du))
            } else {
                Quat::from_rotation_z(dy.atan2(du))
            };
            self.room
                .put(Shape::Block, transform(center, dims(len, 0.115, 0.34), rot), GOLD);
        }
        // Angle-spaced vertical slices fill every corner all the way to |u| = r,
        // with their curved bottom edge tucked inside the 0.34 m-deep gold archivolt.
        let steps = 72usize;
        for i in 0..steps {
            let a0 = i as f32 * PI / steps as f32;
            let a1 = (i + 1) as f32 * PI / steps as f32;
            let u_hi = r * a0.cos();
            let u_lo = r * a1.cos();
            let w = (u_hi - u_lo) + 0.004;
            let u = (u_lo + u_hi) * 0.5;
            let y_bot = h + rise * ((a0 + a1) * 0.5).sin();
            let hh = top - y_bot;
            if hh <= 0.004 {
                continue;
            }
            let y_mid = (y_bot + top) * 0.5;
            self.room
                .block(orient(u, y_mid, 0.), dims(w, hh, 0.312), color);
            for face in [-1., 1.] {
                let probe = orient(u, y_mid, face * 0.3);
                let (skin, offset, thick) = match Room::beyond(probe) {
                    Room::Salon => (color, 0.157, 0.006),
                    Room::Service(_, _, wash) => (wash, 0.160, 0.010),
                    Room::Terrace => (LIMESTONE, 0.160, 0.024),
                };
                self.room
                    .block(orient(u, y_mid, face * offset), dims(w, hh, thick), skin);
            }
        }
    }
    fn column(&mut self, x: f32, z: f32) {
        let p = vec3(x, 0., z);
        self.solid(x, z, 0.76, 7.7, 0.76);
        let mut turn = |part, from: f32, to: f32, r: f32, paint| {
            self.room.put(
                Shape::Joinery(part),
                transform(
                    p + Vec3::Y * (from + to) * 0.5,
                    vec3(r, to - from, r),
                    Quat::IDENTITY,
                ),
                paint,
            );
        };
        turn(Moulding::Base, 0.13, 0.43, 0.445, GOLD);
        turn(Moulding::Shaft, 0.40, 4.72, 0.345, PORPHYRY);
        turn(Moulding::Capital, 4.70, 5.30, 0.47, GOLD);
        // The shaft carries on behind the clerestory to the beams.
        turn(Moulding::Shaft, 5.28, 7.0, 0.315, PORPHYRY);
        turn(Moulding::Capital, 6.90, 7.24, 0.40, GOLD);
        self.room
            .block(p + Vec3::Y * 0.065, vec3(0.94, 0.13, 0.94), PORPHYRY);
    }
    /// Painted fields between beams, each in a gilded cornice with a boss.
    fn coffers(&mut self) {
        self.room
            .block(vec3(0., 7.82, 0.5), vec3(20.7, 0.3, 17.5), DISTEMPER);
        const PITCH: f32 = 3.9;
        for row in COFFER_ROWS.windows(2) {
            let z = (row[0] + row[1]) * 0.5;
            let span = row[1] - row[0];
            for i in 0..6 {
                let x = (i as f32 - 2.5) * PITCH;
                self.room
                    .block(vec3(x, 7.40, z), vec3(0.30, 0.54, span - 0.34), CREAM);
                self.room
                    .block(vec3(x, 7.12, z), vec3(0.15, 0.03, span - 0.34), GOLD);
            }
            let boss = (span / 3.6).min(1.0) * 0.86;
            for i in 0..5 {
                let c = vec3((i as f32 - 2.) * PITCH, 7.67, z);
                let half = vec2(PITCH * 0.5 - 0.15, span * 0.5 - 0.175);
                for (out, reach, long) in [
                    (Vec3::X, half.x, half.y),
                    (Vec3::NEG_X, half.x, half.y),
                    (Vec3::Z, half.y, half.x),
                    (Vec3::NEG_Z, half.y, half.x),
                ] {
                    // The cove springs from the beam and dies on the field.
                    self.room.put(
                        Shape::Joinery(Moulding::Cornice),
                        Mat4::from_cols(
                            (Vec3::Y.cross(out) * long * 2.).extend(0.),
                            (Vec3::Y * 0.26).extend(0.),
                            (-out * 0.24).extend(0.),
                            (c + out * reach - Vec3::Y * 0.13).extend(1.),
                        ),
                        CREAM,
                    );
                    self.room.put(
                        Shape::Joinery(Moulding::Frame),
                        Mat4::from_cols(
                            (Vec3::Y.cross(out) * (long - 0.42) * 2.).extend(0.),
                            (out * 0.075).extend(0.),
                            (Vec3::NEG_Y * 0.045).extend(0.),
                            (c + out * (reach - 0.42)).extend(1.),
                        ),
                        GOLD,
                    );
                }
                self.room.put(
                    Shape::Joinery(Moulding::Rosette),
                    transform(c, Vec3::splat(boss), Quat::from_rotation_x(FRAC_PI_2)),
                    GOLD,
                );
            }
        }
    }
    fn ballroom(&mut self, mirror: bool) {
        self.fixture("floor", vec3(0., 0., 0.5), Access::Finish, |h| {
            h.room.block(
                vec3(0., -0.055, 0.5),
                vec3(20., 0.11, 17.),
                if mirror {
                    Paint::new(0x8a1928, 0.59, 0.03, 0., 3.)
                } else {
                    Paint::new(0x9c9183, 0.46, 0., 0., 1.)
                },
            );
        });
        self.fixture("runner", vec3(0., 0., 0.5), Access::Removable, |h| {
            h.asset("runner", 0, at(vec3(0., 0., 0.5), 0.));
            h.solid(0., 0.5, 4.75, 0.016, 17.);
        });
        self.fixture("ceiling", vec3(0., 7.82, 0.5), Access::Removable, |h| {
            if mirror {
                return;
            }
            h.coffers();
        });
        if !mirror {
            for s in [-1., 1.] {
                // An arch opens between them, from the gallery to the stairs.
                for (z, w) in [(-5.1, 5.8), (5.6, 6.8)] {
                    self.clerestory(vec3(10. * s, 5.28, z), -s * FRAC_PI_2, w, 2.44, 3);
                }
                self.clerestory(vec3(6.91 * s, 4.52, -8.), 0., 6.18, 3.19, 3);
            }
            self.clerestory(vec3(0., 5.28, 9.), PI, 20., 2.44, 10);
            self.room
                .block(vec3(0., 7.25, -8.02), vec3(7.76, 0.96, 0.33), TIMBER);
            for y in [6.78, 7.46] {
                self.room
                    .block(vec3(0., y, -8.02), vec3(7.78, 0.067, 0.405), GOLD);
            }
        }
        for (j, &p) in TABLES.iter().enumerate() {
            let c = xz(p, 0.);
            self.fixture("table", c, Access::Movable, |h| {
                if mirror && j == 0 {
                    return;
                }
                h.asset("table", j as u32, at(c, 0.));
                h.room.shade(c + Vec3::Y * 0.014, 2.35, 2.35);
                h.lamps.push(crate::stage::Lamp {
                    at: c + Vec3::Y * 1.56,
                    intensity: vec3(1.48, 0.82, 0.42),
                    axis: Vec3::ZERO,
                    radius: 4.5,
                    core: 0.78,
                    flame: true,
                });
                // Candlelight bounced off the cream linen tablecloth skirt reaches
                // the surrounding banquet chairs, guests' laps, dado and floor.
                for i in 0..4 {
                    let out = radial(i as f32 * FRAC_PI_2 + PI * 0.25);
                    h.lamps.push(crate::stage::Lamp {
                        at: c + out * 1.08 + Vec3::Y * 0.72,
                        intensity: vec3(0.56, 0.36, 0.20),
                        axis: (out * 0.75 - Vec3::Y * 0.66).normalize(),
                        radius: 3.4,
                        core: 0.85,
                        flame: true,
                    });
                }
            });
            for i in 0..8 {
                let a = i as f32 * TAU / 8.;
                let q = c + radial(a) * 1.47;
                self.banquet_chair(q, j as u32, a + PI, mirror && j == 0);
            }
        }
        if !mirror {
            self.asset("soiree", 0, Mat4::IDENTITY);
        }
        for s in [-1., 1.] {
            let wing = if s < 0. { JADE } else { PLUM };
            self.panel(10. * s, -5.1, 5.8, 5.3, wing, Mount::Side);
            self.panel(10. * s, 5.6, 6.8, 5.3, wing, Mount::Side);
            self.panel(s * 6.93, -8., 6.14, 4.55, JADE, Mount::Front);
            self.panel(s * 6.53, 9., 6.94, 5.3, INK, Mount::Front);
            self.arch(10. * s, 0., 2.2, 2.7, 0.79, true);
            self.spandrel(10. * s, 0., 2.2, 2.7, 0.79, 3.57, true, wing);
            if mirror {
                self.lintel(vec3(10. * s, 3.57, 0.), 4.4, 1.74, true, wing);
            } else {
                // The gallery hides the rest, and an arch stands on it.
                let tall = upstairs::GALLERY - 3.57;
                let mid = vec3(10. * s, 3.57 + tall * 0.5, 0.);
                self.block(mid, vec3(0.32, tall, 4.4), wing);
            }
            // Veined porphyry stone threshold and brass expansion strips bridging
            // the raw seam between ballroom marble and the kitchen/suites floors.
            self.room
                .block(vec3(10. * s, 0.004, 0.), vec3(0.36, 0.008, 4.12), PORPHYRY);
            for dx in [-0.186, 0.186] {
                self.room.block(
                    vec3(10. * s + dx, 0.0045, 0.),
                    vec3(0.016, 0.009, 4.12),
                    GOLD,
                );
            }
            if mirror {
                self.sign(
                    if s < 0. { 1 } else { 2 },
                    vec3(9.79 * s, 3.924, 0.),
                    -s * FRAC_PI_2,
                    1.2,
                );
                self.sign(4, vec3(10.22 * s, 3.924, 0.), s * FRAC_PI_2, 1.2);
            }
            for z in [-8., -4.1, 4.1, 9.] {
                self.column(10. * s, z);
            }
            for z in [-7.5, 8.5] {
                let p = vec3(3.65 * s, 0., z);
                // The south pair carries the gallery.
                let tall = if mirror || z < 0. {
                    5.
                } else {
                    upstairs::UNDER
                };
                self.block(p + Vec3::Y * tall * 0.5, vec3(0.28, tall, 0.28), GOLD);
                // One rope of flowers winds up each post.
                self.room.garland(
                    |t| {
                        let out = radial(s * (t * 9.4 + z));
                        (p + out * 0.17 + Vec3::Y * (0.14 + 0.84 * tall * t), out)
                    },
                    0.125,
                    92,
                    (p.x + p.z * 3.).abs() as usize,
                );
            }
            let window = vec3(3.18 * s, 0., -7.93);
            self.solid(window.x, window.z, 1.22, 4.3, 0.19);
            self.room.block(
                window + Vec3::Y * 2.18,
                vec3(1.19, 4.35, 0.059),
                GLASS.alpha(0.34),
            );
            for u in [-0.59, 0., 0.59] {
                self.room
                    .block(window + vec3(u, 2.19, 0.), vec3(0.059, 4.38, 0.121), TIMBER);
            }
            for y in 0..7 {
                self.room.block(
                    window + Vec3::Y * (0.08 + y as f32 * 0.708),
                    vec3(1.2, 0.043, 0.14),
                    BRONZE,
                );
            }
            let garden_h = if mirror { 5.86 } else { 6.51 };
            self.room.put(
                Shape::Velvet,
                transform(
                    vec3(3.91 * s, 0., -7.75),
                    vec3(1.46, garden_h, 1.),
                    Quat::IDENTITY,
                ),
                SILK,
            );
            // Gilded curtain rod, turned finials and carved mahogany-and-gold pelmet
            // crowning each Garden arch curtain so the top heading tucks cleanly inside.
            let g_rod_y = garden_h - 0.01;
            self.room.rod(
                vec3(3.91 * s - 0.90, g_rod_y, -7.74),
                vec3(3.91 * s + 0.90, g_rod_y, -7.74),
                0.026,
                GOLD,
            );
            for end in [-0.94, 0.94] {
                self.room.oval(
                    vec3(3.91 * s + end, g_rod_y, -7.74),
                    vec3(0.058, 0.044, 0.044),
                    GOLD,
                );
            }
            for br in [-0.74, 0.74] {
                self.room.rod(
                    vec3(3.91 * s + br, g_rod_y, -7.95),
                    vec3(3.91 * s + br, g_rod_y, -7.73),
                    0.016,
                    BRONZE,
                );
            }
            self.room.block(
                vec3(3.91 * s, garden_h + 0.015, -7.73),
                vec3(1.76, 0.19, 0.34),
                TIMBER,
            );
            for dy in [-0.098, 0.098] {
                self.room.block(
                    vec3(3.91 * s, garden_h + 0.015 + dy, -7.72),
                    vec3(1.80, 0.026, 0.37),
                    GOLD,
                );
            }
            // Matching gilded rod, finials and pelmet box for Kitchen & Suites arch drapes.
            let s_rod_y = if mirror { 4.99 } else { upstairs::UNDER - 0.19 };
            for dir in [-1., 1.] {
                self.room.put(
                    Shape::Velvet,
                    transform(
                        vec3(9.75 * s, 0., 2.33 * dir),
                        vec3(1.13, s_rod_y + 0.05, 1.),
                        Quat::from_rotation_y(-s * FRAC_PI_2),
                    ),
                    SILK,
                );
                self.room.rod(
                    vec3(9.74 * s, s_rod_y, 2.33 * dir - 0.70),
                    vec3(9.74 * s, s_rod_y, 2.33 * dir + 0.70),
                    0.024,
                    GOLD,
                );
                for end in [-0.74, 0.74] {
                    self.room.oval(
                        vec3(9.74 * s, s_rod_y, 2.33 * dir + end),
                        vec3(0.042, 0.042, 0.056),
                        GOLD,
                    );
                }
                for br in [-0.56, 0.56] {
                    self.room.rod(
                        vec3(9.94 * s, s_rod_y, 2.33 * dir + br),
                        vec3(9.73 * s, s_rod_y, 2.33 * dir + br),
                        0.015,
                        BRONZE,
                    );
                }
                self.room.block(
                    vec3(9.73 * s, s_rod_y + 0.02, 2.33 * dir),
                    vec3(0.32, 0.175, 1.38),
                    TIMBER,
                );
                for dy in [-0.090, 0.090] {
                    self.room.block(
                        vec3(9.72 * s, s_rod_y + 0.02 + dy, 2.33 * dir),
                        vec3(0.35, 0.024, 1.42),
                        GOLD,
                    );
                }
            }
        }
        self.fixture("tripod", vec3(7.85, 0., 1.08), Access::Movable, |h| {
            h.asset("camera", 0, at(vec3(7.85, 0., 1.08), -1.82));
            h.room.shade(vec3(7.85, 0.017, 1.08), 1.24, 1.07);
        });
        self.arch(0., -7.62, 3.62, 4.29, 1.52, false);
        let (mid, tall) = if mirror { (5.14, 1.54) } else { (5.59, 2.44) };
        self.room
            .block(vec3(0., mid, -7.96), vec3(7.74, tall, 0.10), SILK);
        // Outdoors the same wall is dressed stone.
        for row in 0..6 {
            let y = mid + tall * ((row as f32 + 0.5) / 6. - 0.5);
            let lean = (row % 2) as f32 * 0.5;
            for j in 0..6 + row % 2 {
                let x = (j as f32 - 2.5 - lean) * 1.29;
                let (a, b) = ((x - 0.645).max(-3.87), (x + 0.645).min(3.87));
                self.room.block(
                    vec3((a + b) * 0.5, y, -8.08),
                    vec3(b - a - 0.012, tall / 6. - 0.012, 0.14),
                    LIMESTONE,
                );
            }
        }
        for i in 0..=44 {
            let a = i as f32 * PI / 44.;
            let p = vec3(3.64 * a.cos(), 4.24 + 1.57 * a.sin(), -7.5);
            self.room
                .rod(vec3(0., 4.33, -7.845), p - Vec3::Z * 0.24, 0.012, GOLD);
        }
        self.room.garland(
            |t| {
                let a = t * PI;
                let out = vec3(a.cos(), a.sin(), 0.);
                let sag = 0.03 * (a * 11.).sin();
                let p = vec3(3.64 * a.cos(), 4.24 + 1.57 * a.sin(), -7.46);
                (p + out * sag, (out * 0.45 + Vec3::Z).normalize())
            },
            0.17,
            210,
            5,
        );
        // Transom bar across the springing line carries the fanlight hub and sign.
        self.room
            .block(vec3(0., 4.32, -7.80), vec3(7.24, 0.14, 0.12), TIMBER);
        for dy in [-0.078, 0.078] {
            self.room
                .block(vec3(0., 4.32 + dy, -7.80), vec3(7.28, 0.022, 0.15), GOLD);
        }
        self.sign(0, vec3(0., 4.32, -7.71), 0., 1.2);
        self.sign(4, vec3(0., 4.78, -8.165), PI, 1.2);
        if !mirror {
            for z in COFFER_ROWS {
                self.room
                    .block(vec3(0., 7.3, z), vec3(20., 0.66, 0.35), CREAM);
                self.room
                    .block(vec3(0., 6.96, z), vec3(20., 0.054, 0.39), GOLD);
                // Keep four interior fairy-light strings well clear of the end walls.
                if !(-6.0..=4.5).contains(&z) {
                    continue;
                }
                for i in -25..=25 {
                    let x = i as f32 * 0.39;
                    let p = vec3(x, 5.05 + 0.018 * x * x, z);
                    self.room.put(
                        Shape::Block,
                        transform(
                            p,
                            vec3(0.42, 0.019, 0.022),
                            Quat::from_rotation_z(0.036 * x),
                        ),
                        TIMBER,
                    );
                    self.room
                        .oval(p - Vec3::Y * 0.049, Vec3::splat(0.024), BULB);
                    if i % 4 == 0 {
                        self.light(p, 0.56);
                    }
                }
            }
        }
        // The last one stands behind whoever comes in, and lights the faces
        // that turn to greet them.
        for z in [-4., 2.1, if mirror { 7.7 } else { 5.15 }] {
            let bottom = if z < 0. { 4.15 } else { 3.85 };
            self.fixture("chandelier", vec3(0., bottom, z), Access::Removable, |h| {
                if mirror {
                    return;
                }
                h.room.asset("chandelier", 0, at(vec3(0., bottom, z), 0.));
                h.room.disc(vec3(0., 6.81, z), 0.025, 1.72, GOLD);
                h.lamp(
                    vec3(0., bottom + 0.09, z),
                    vec3(11.0, 6.8, 3.8),
                    -Vec3::Y,
                    13.5,
                    1.34,
                );
                for i in 0..12 {
                    h.light(
                        vec3(0., bottom + 0.88, z) + radial(i as f32 * TAU / 12.) * 0.81,
                        0.76,
                    );
                }
            });
        }
        for i in 0..362 {
            let n = |k: usize| hash(i * 7 + k);
            let p = match i {
                0..276 => vec3((n(0) - 0.5) * 7.35, 0., hash(i + 178) * 15.6 - 7.4),
                // Thickest round the hem of the bride, then along the runner
                // to the guest. These lift as the evening opens.
                276..318 => vec3(0., 0., 3.75) + radial(n(1) * TAU) * (0.6 + 1.1 * n(2) * n(3)),
                _ => vec3((n(1) - 0.5) * 2.7, 0., 4.3 + 3.2 * n(2)),
            };
            let p = p.with_y(0.017);
            // Hers are larger, and pale enough to show against the carpet.
            let (size, pick) = if i < 276 {
                (0.019, i)
            } else {
                (0.026, 8 * i + [0, 2, 5, 7][i % 4])
            };
            self.room.fallen_petal(p, size, pick);
            self.room.petal_shade(p);
        }
    }
    fn wings(&mut self, balcony: bool, mirror: bool) {
        self.fixture("floor", vec3(0., 0., -12.5), Access::Finish, |h| {
            h.room.block(
                vec3(0., -0.04, -12.5),
                vec3(48., 0.08, 9.),
                Paint::new(0x7f7b72, 0.72, 0., 0., 1.),
            );
        });
        self.fixture("floor", vec3(0., 0., 13.), Access::Finish, |h| {
            h.room.block(
                vec3(0., -0.04, 13.),
                vec3(48., 0.08, 8.),
                Paint::new(0x585865, 0.62, 0., 0., 1.),
            );
        });
        self.room
            .block(vec3(0., 5.32, 13.), vec3(48., 0.23, 8.05), PLASTER);
        self.panel(0., 17., 48., 5.3, INK, Mount::Front);
        for s in [-1., 1.] {
            let wing = if s < 0. { JADE } else { PLUM };
            self.fixture("floor", vec3(17. * s, 0., 0.5), Access::Finish, |h| {
                h.room.block(
                    vec3(17. * s, -0.04, 0.5),
                    vec3(14., 0.08, 17.),
                    Paint::new(if s < 0. { 0x74838a } else { 0x7a6047 }, 0.54, 0., 0., 1.),
                );
            });
            if mirror {
                self.room
                    .block(vec3(17. * s, 5.3, 0.5), vec3(14., 0.26, 17.), PLASTER);
            }
            self.panel(23.965 * s, 0.5, 17., 5.3, wing, Mount::Side);
            self.panel(24. * s, 13., 8., 5.3, INK, Mount::Side);
            for z in [-8., 9.] {
                self.panel(14.6 * s, z, 9.2, 5.3, wing, Mount::Front);
                self.panel(23.4 * s, z, 1.2, 5.3, wing, Mount::Front);
                self.arch(21. * s, z, 1.8, 2.4, 0.79, false);
                self.spandrel(21. * s, z, 1.8, 2.4, 0.79, 3.32, false, wing);
                self.lintel(vec3(21. * s, 3.32, z), 3.6, 1.98, false, wing);
                let sign = if z < 0. { 1. } else { -1. };
                self.sign(
                    if z < 0. { 0 } else { 3 },
                    vec3(21. * s, 3.78, z + sign * 0.22),
                    if z < 0. { 0. } else { PI },
                    1.2,
                );
                self.sign(
                    if s < 0. { 1 } else { 2 },
                    vec3(21. * s, 3.78, z - sign * 0.22),
                    if z < 0. { PI } else { 0. },
                    1.2,
                );
            }
            for j in 0..CARS_PER_SIDE {
                let x = s * (6. + 6. * j as f32);
                let seed = j + if s > 0. { CARS_PER_SIDE } else { 0 };
                self.fixture("car", vec3(x, 0., 13.5), Access::Movable, |h| {
                    h.car(vec3(x, 0., 13.5), seed);
                });
                // Two lamps along each tube, the last one of them failing.
                let worn = if s > 0. && j + 1 == CARS_PER_SIDE {
                    0.12
                } else {
                    1.
                };
                for z in [11.3, 14.7] {
                    self.lamp(
                        vec3(x - 2.1, 4.9, z),
                        vec3(6.6, 7.5, 7.4) * worn,
                        -Vec3::Y,
                        8.6,
                        1.3,
                    );
                }
                let batten = Paint::new(0x464a4d, 0.42, 0.65, 0., 0.);
                self.room
                    .block(vec3(x - 2.1, 5.188, 13.), vec3(0.13, 0.042, 6.76), batten);
                for end in [-3.36, 3.36] {
                    self.room.block(
                        vec3(x - 2.1, 5.152, 13. + end),
                        vec3(0.118, 0.088, 0.055),
                        batten,
                    );
                }
                self.room
                    .block(vec3(x - 2.1, 5.13, 13.), vec3(0.082, 0.062, 6.68), tube(worn));
            }
            for i in 0..7 {
                let z = 0.5 + (i as f32 - 3.) * 2.3;
                // Beams stop at the stairwell.
                let near = if mirror { 10.15 } else { upstairs::beam(z) };
                self.room.block(
                    vec3((near + 23.85) * 0.5 * s, 5.06, z),
                    vec3(23.85 - near, 0.22, 0.19),
                    CREAM,
                );
            }
            for i in 0..5 {
                let x = s * (1.5 + 4.5 * i as f32);
                self.room
                    .block(vec3(x, 5.11, 13.), vec3(0.17, 0.20, 7.7), BRONZE);
            }
            for z in [-5.4, 5.4] {
                if s < 0. {
                    self.buffet(z);
                }
            }
        }
        // Painted bay lines start behind the floor drain gutter and frame all six bays evenly.
        let bay_paint = Paint::new(0xc7bfaa, 0.72, 0., 0., 0.);
        for x in [-21., -15., -9., -3., 3., 9., 15., 21.] {
            self.room
                .block(vec3(x, 0.0025, 13.85), vec3(0.064, 0.005, 5.5), bay_paint);
        }
        for x in dream_scenery::PIERS {
            for (y, h, wide, deep, paint) in [
                (0.09, 0.18, 0.60, 0.26, LIMESTONE),
                (0.82, 1.28, 0.50, 0.20, OXBLOOD),
                (1.485, 0.05, 0.54, 0.23, LIMESTONE),
                (3.09, 3.16, 0.48, 0.19, SOOTY),
                (4.78, 0.22, 0.62, 0.26, LIMESTONE),
            ] {
                let at = vec3(x, y, 16.84 - 0.5 * deep);
                self.room.block(at, vec3(wide, h, deep), paint);
            }
        }
        self.asset("galley", 0, Mat4::IDENTITY);
        for p in [
            vec3(-20., 2.72, -2.75),
            vec3(-20.8, 2.72, 0.35),
            vec3(-20., 2.72, 2.75),
        ] {
            self.pendant(p);
        }
        // Rising translucent curl-noise steam plumes (VAPOUR style 177) above the simmering
        // copper marmite on the south prep table, the north braiser and the range stockpot.
        for &(base, height, spread, seed_base) in &[
            (vec3(-19.44, 1.24, 2.75), 0.86_f32, 0.44_f32, 0.13_f32),
            (vec3(-19.44, 1.15, -2.75), 0.76_f32, 0.38_f32, 0.47_f32),
            (vec3(-10.63, 1.20, -6.00), 0.96_f32, 0.48_f32, 0.81_f32),
        ] {
            for k in 0..4 {
                let t = k as f32 / 3.0;
                let y = base.y + height * t;
                let drift = vec3(-0.08 * t, 0., 0.04 * (k as f32 * 1.9).sin() * t);
                let size = spread * (0.68 + 0.75 * t);
                let alpha = 0.19 * (1.0 - 0.50 * t);
                let yaw = k as f32 * 0.85 + seed_base * 6.0;
                let q = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(FRAC_PI_2);
                self.room.put(
                    Shape::Plane,
                    transform(base + drift + Vec3::Y * (y - base.y), vec3(size, 1., size), q),
                    Paint::new(0xf2ede4, 0.3 + 0.45 * t, seed_base + 0.19 * k as f32, 0., 177.)
                        .alpha(alpha),
                );
            }
        }
        self.asset("motor court", 0, Mat4::IDENTITY);
        self.asset("landing", 0, Mat4::IDENTITY);
        self.asset("litter", 0, Mat4::IDENTITY);
        self.fixture("rug", vec3(17.5, 0., 0.), Access::Movable, |h| {
            h.asset("rug", 1, at(vec3(17.5, 0., 0.), FRAC_PI_2));
        });
        // Flat woven gallery runner down the terrace-to-garage axis (4 mm thick so its
        // binding edge never reads like a raised step), distinct from the ballroom runner.
        self.fixture("gallery runner", vec3(20.65, 0., 0.4), Access::Removable, |h| {
            let cut = Mat4::from_scale(vec3(0.42, 0.25, 0.87));
            h.asset("runner", 0, at(vec3(20.65, 0., 0.4), 0.) * cut);
        });
        // Warm Art Deco alabaster ceiling pendants along the suites gallery so the floor,
        // runner, benches, luggage and cream ceiling carry genuine warm night bounce light.
        for &(x, z, power) in &[
            (19.6, -4.1, 3.3_f32),
            (19.6, 0.5, 3.3_f32),
            (19.6, 5.1, 3.3_f32),
            (14.5, -1.8, 2.1_f32),
            (14.5, 2.8, 2.1_f32),
        ] {
            self.alabaster(vec3(x, 4.94, z), 1.02, power);
        }
        // The lamps on the two hall tables light their marble tops, legs and floor below
        // without blowing out the silk damask behind the shade.
        for (p, pull) in [
            (vec3(12.68, 1.24, 8.63), vec3(0., -0.14, -0.14)),
            (vec3(23.60, 1.24, -0.13), vec3(-0.18, -0.14, 0.)),
        ] {
            self.light(p, 0.95);
            self.lamp(p + pull, WARM * 1.25, Vec3::ZERO, 4.6, 0.34);
        }
        // Two cases stand ready by the door of 302, one of them on the bench.
        for (seed, p, turn) in [
            (3, vec3(23.44, 0., -2.92), -1.38),
            (2, vec3(23.42, 0.47, -3.86), -1.62),
        ] {
            self.asset("suitcase", seed, at(p, turn));
        }
        for (j, z) in SUITES.into_iter().enumerate() {
            self.fixture("door", vec3(23.68, 0., z), Access::Removable, |h| {
                h.asset("door", j as u32, at(vec3(23.68, 0., z), -FRAC_PI_2));
                h.sign(5 + j, vec3(23.591, 1.775, z), -FRAC_PI_2, 0.27);
                // Framed brass door transom sconce rather than an unmounted bare cylinder.
                h.room
                    .block(vec3(23.79, 2.94, z), vec3(0.026, 0.34, 0.13), BRONZE);
                h.room
                    .block(vec3(23.775, 2.94, z), vec3(0.012, 0.31, 0.105), GOLD);
                for dy in [-0.125, 0.125] {
                    h.room.block(
                        vec3(23.73, 2.94 + dy, z),
                        vec3(0.125, 0.018, 0.115),
                        BRONZE,
                    );
                    h.room
                        .disc(vec3(23.69, 2.94 + dy * 1.08, z), 0.062, 0.022, GOLD);
                }
                h.room.disc(vec3(23.69, 2.94, z), 0.046, 0.24, BULB);
                for dz in [-0.048, 0.048] {
                    h.room.rod(
                        vec3(23.645, 2.815, z + dz),
                        vec3(23.645, 3.065, z + dz),
                        0.004,
                        GOLD,
                    );
                }
                h.light(vec3(23.52, 2.94, z), 1.25);
                h.lamp(
                    vec3(22.81, 2.78, z),
                    vec3(2.45, 1.70, 0.74),
                    Vec3::NEG_Y * 0.65,
                    5.8,
                    0.62,
                );
            });
        }
        self.planters();
        for (a, b) in [
            (vec2(-23.94, -8.), vec2(-23.94, -16.94)),
            (vec2(-23.94, -16.94), vec2(23.94, -16.94)),
            (vec2(23.94, -16.94), vec2(23.94, -8.)),
        ] {
            self.railing(a, b);
        }
        self.pavilion(balcony);
        // Warm desk banker's lamp on the valet podium and an industrial wall bulkhead lamp
        // on the north brick apron so the lower-left garage entrance is warmly lit, not a void.
        self.lamp(
            vec3(4.92, 1.35, 9.68),
            vec3(2.45, 1.72, 0.90),
            vec3(-0.32, -0.86, 0.38),
            6.0,
            0.34,
        );
        self.room
            .block(vec3(3.65, 2.52, 9.20), vec3(0.24, 0.16, 0.045), BRONZE);
        self.room
            .oval(vec3(3.65, 2.52, 9.25), vec3(0.085, 0.062, 0.055), BULB);
        self.lamp(
            vec3(3.65, 2.44, 9.42),
            vec3(3.2, 2.35, 1.45),
            vec3(0., -0.55, 0.83),
            7.2,
            0.42,
        );
        for (j, x) in [1.2, 2.05].into_iter().enumerate() {
            self.fixture("suitcase", vec3(x, 0., 13.), Access::Movable, |h| {
                // Face the buckled front, travel stickers and hotel tag toward the valet and garage aisle.
                h.asset(
                    "suitcase",
                    j as u32,
                    at(vec3(x, 0., 13.), if j == 0 { PI + 0.22 } else { PI - 0.34 }),
                );
                h.room.shade(vec3(x, 0.017, 13.), 0.91, 0.61);
            });
        }
    }
    // The dance unfurls the canopy. Keep the columns in the floor plan
    // throughout the party, including when somebody is already on the deck.
    fn pavilion(&mut self, open: bool) {
        let center = vec3(8., 4., -12.);
        self.pergola(center - Vec3::Y * 4.);
        if !open {
            for s in [-1., 1.] {
                let roll = center + vec3(s * 3., 0.14, 0.);
                self.room
                    .rod(roll - Vec3::Z * 2.6, roll + Vec3::Z * 2.6, 0.092, SILK);
            }
            return;
        }
        self.room.block(
            vec3(8., 0.012, -12.),
            vec3(5.94, 0.024, 5.13),
            Paint::new(0x983754, 0.72, 0., 0., 5.),
        );
        for s in [-1., 1.] {
            for d in [0.11, 0.16] {
                // Stop the Z-strips inside the X-strips so the corner frames never z-fight.
                self.room.block(
                    vec3(8. + (3. - d) * s, 0.025, -12.),
                    vec3(0.021, 0.004, 2. * (2.6 - d) - 0.021),
                    GOLD,
                );
                self.room.block(
                    vec3(8., 0.025, -12. + (2.6 - d) * s),
                    vec3(2. * (3. - d) + 0.021, 0.004, 0.021),
                    GOLD,
                );
            }
            let edge = center + Vec3::X * (3. * s);
            let peak = center + Vec3::Y * 0.91;
            for j in 0..20 {
                let t = (j as f32 + 0.5) / 20.;
                let p = edge.lerp(peak, t);
                let mut q = p;
                q.y -= 0.108 * (t * PI).sin();
                self.room
                    .rod(q + Vec3::Z * 2.76, q - Vec3::Z * 2.76, 0.096, SILK);
            }
            for j in 0..23 {
                let u = (j as f32 - 11.) / 11.;
                self.room.oval(
                    center + vec3(2.85 * u, 0.91 * (1. - u.abs()) - 0.062, s * 2.77),
                    Vec3::splat(0.034),
                    BULB,
                );
            }
        }
        for u in [-1.0_f32, 0., 1.] {
            let p = center + vec3(0., -1.05 + 0.295 * u.abs(), 1.47 * u);
            self.room.rod(p, p + Vec3::Y * 1.89, 0.009, GOLD);
            self.room.oval(p, vec3(0.126, 0.194, 0.126), BULB);
            self.light(p, 1.1);
        }
    }
    fn car(&mut self, base: Vec3, seed: u32) {
        assert!(self.asset("car", seed, at(base, PI)));
        self.room.shade(base + Vec3::Y * 0.017, 3.4, 6.41);
    }
    /// A frosted bowl on a rod, hung this far below the ceiling.
    fn alabaster(&mut self, top: Vec3, hang: f32, power: f32) {
        let p = top - Vec3::Y * hang;
        self.room.disc(top, 0.11, 0.04, GOLD);
        self.room.rod(top, p + Vec3::Y * 0.18, 0.011, BRONZE);
        self.room.disc(p + Vec3::Y * 0.17, 0.27, 0.028, GOLD);
        self.room
            .oval(p + Vec3::Y * 0.07, vec3(0.24, 0.14, 0.24), ALABASTER);
        self.room.oval(p - Vec3::Y * 0.08, Vec3::splat(0.032), GOLD);
        self.lamp(p - Vec3::Y * 0.14, WARM * power, Vec3::ZERO, 10.5, 0.72);
    }
    fn buffet(&mut self, z: f32) {
        self.block(vec3(-16., 0.472, z), vec3(6., 0.944, 1.6), TIMBER);
        self.room.block(
            vec3(-16., 0.942, z),
            vec3(6.1, 0.119, 1.72),
            Paint::new(0xf2debe, 0.22, 0.2, 0., 1.),
        );
        for s in [-1., 1.] {
            for i in 0..9 {
                let x = i as f32 * 0.643 - 18.57;
                self.room
                    .block(vec3(x, 0.47, z + 0.803 * s), vec3(0.603, 0.72, 0.028), GOLD);
                self.room.block(
                    vec3(x, 0.47, z + 0.827 * s),
                    vec3(0.548, 0.654, 0.039),
                    JADE,
                );
            }
        }
        // Hung clear of the sign over the garage door.
        for x in [-17., -15.3, -13.6] {
            self.pendant(vec3(x, 2.72, z));
        }
    }
    fn pendant(&mut self, rim: Vec3) {
        self.room.asset("pendant", 0, at(rim, 0.));
        // Focused neutral work pool without oversized glare sprites that wash out the shelves.
        self.lamp(rim - Vec3::Y * 0.08, COLD * 2.35, -Vec3::Y, 6.2, 0.50);
        self.bulbs
            .push(LightPoint::new(rim - Vec3::Y * 0.03, COLD * 0.24, 0.30));
    }
    fn partition(&mut self, cuts: &[Cut]) {
        self.lintel(vec3(0., 3.0, 9.), 6.12, 2.3, false, INK);
        for side in [-1., 1.] {
            self.block(vec3(3.05 * side, 1.5, 9.), vec3(0.2, 3., 0.44), TIMBER);
            self.room
                .block(vec3(3.05 * side, 1.5, 9.), vec3(0.035, 3., 0.458), GOLD);
        }
        // Attach ornament to the surviving wood itself. This material
        // looks up one continuous design across cuts of arbitrary size.
        let lacquer = Paint::new(0x834342, 0., 9., 6., 34.);
        let infill = self.fracture(
            vec3(0., 0., 9.),
            vec3(6., 3., 0.4),
            lacquer,
            Mount::Garage(cuts),
        );
        if infill.is_none() && cuts.is_empty() {
            self.block(vec3(0., 1.5, 9.), vec3(6., 3., 0.4), lacquer);
        } else if infill.is_none() {
            let disks = cuts
                .iter()
                .map(|c| dream_scenery::cutout::Disc {
                    center: vec2(c.x, c.y),
                    radius: c.radius,
                })
                .collect::<Vec<_>>();
            let wall =
                dream_scenery::cutout::partition(6., 3., 0.4, &disks).expect("checked apertures");
            for &[x, y, z, w, h, d] in &wall.boxes {
                self.collider(Mat4::IDENTITY, vec3(x, y, z + 9.), vec3(w, h, d));
            }
            self.room.painted(wall, at(vec3(0., 0., 9.), 0.), lacquer);
        }
        // The lamps and stepped jambs are on the permanent wall, never
        // on the removable infill.
        for side in [-1., 1.] {
            for hand in [-1., 1.] {
                let edge = vec3(hand * 3.25, 0., 9. + 0.212 * side);
                self.room
                    .block(edge + Vec3::Y * 1.503, vec3(0.38, 3.02, 0.082), TIMBER);
                for d in [-0.147, -0.117, 0.117, 0.147] {
                    self.room.block(
                        edge + vec3(d, 1.506, side * 0.042),
                        vec3(0.016, 2.989, 0.025),
                        GOLD,
                    );
                }
                let lamp = edge + vec3(0., 1.81, side * 0.061);
                self.room
                    .asset("sconce", 1, at(lamp, if side < 0. { PI } else { 0. }));
                self.wash(
                    lamp + vec3(0., 0.28, side * 0.24),
                    1.48,
                    vec3(-hand * 0.55, -0.23, side * 0.25),
                );
            }
            for (y, h, depth, paint) in [
                (3.127, 0.251, 0.11, TIMBER),
                (3.047, 0.024, 0.153, GOLD),
                (3.203, 0.05, 0.136, BRONZE),
                (3.254, 0.015, 0.124, GOLD),
            ] {
                self.room
                    .block(vec3(0., y, 9. + side * 0.222), vec3(6.91, h, depth), paint);
            }
        }
        self.sign(3, vec3(0., 3.51, 8.79), PI, 1.2);
        self.sign(4, vec3(0., 3.51, 9.21), 0., 1.2);
    }
    /// Build a single preview using the same solids as the final scene.
    /// The placement search can translate these boxes without recreating
    /// meshes, the hotel, or a navigation mesh at every trial position.
    pub fn footprint(&self, prop: &Prop) -> Vec<Solid> {
        let mut h = self.single_prop(prop);
        for stand in h.stands {
            h.solids.push(crate::dynamics::Stand::solid(stand.at()));
        }
        h.solids
    }

    /// Only pass a validated recipe. Keep the rendered faces as well as
    /// the collision boxes when another design rests on this one.
    pub(crate) fn single_prop(&self, prop: &Prop) -> Self {
        let mut h = Self {
            seed: self.seed,
            gravity: self.gravity,
            crafts: self.crafts.clone(),
            ..Self::default()
        };
        h.prop(prop);
        h
    }
    pub(crate) fn design_solids(bounds: Vec<[f32; 6]>) -> impl Iterator<Item = Solid> {
        bounds
            .into_iter()
            .filter(|[_, y, _, _, h, _]| y + h * 0.5 > 0.)
            .map(|[x, y, z, w, h, d]| Solid::new(vec3(x, y, z), vec3(w, h, d)).as_step())
    }

    fn prop(&mut self, p: &Prop) {
        if p.loose.is_some() {
            let start = self.solids.len();
            self.loose.push(p.clone());
            self.prop_solids.push(start..start);
            return;
        }
        // Glow drives a design's own light sources and spares its body.
        if let Some(design) = p.finish.glow.and_then(|g| p.design.as_ref()?.powered(g)) {
            let mut p = p.clone();
            p.design = Some(design);
            p.finish.glow = None;
            return self.prop(&p);
        }
        let start = self.solids.len();
        self.transformed(
            xz(p.at(), 0.),
            &p.finish,
            SurfaceOwner::Prop(self.prop_solids.len()),
            |h| h.draw_prop(p),
        );
        if p.asset == "chair" {
            self.bind_chair(
                SurfaceOwner::Prop(self.prop_solids.len()),
                p.variant(self.seed) % 12,
                at(xz(p.at(), 0.), 0.),
                start,
                p.finish.fall,
            );
        }
        self.prop_solids.push(start..self.solids.len());
    }
    fn prop_seed(p: &Prop, seed: u32) -> u32 {
        p.finish
            .spill
            .as_ref()
            .map_or_else(|| p.variant(seed) % 12, |s| s.seed)
    }
    fn draw_prop(&mut self, p: &Prop) {
        if matches!(p.asset.as_str(), "table" | "rug") {
            let f = dream_scenery::form(&p.asset, 0).unwrap();
            let y = if p.asset == "table" { 0.79 } else { 0.024 };
            self.fabric_props
                .insert(self.fabrics.len(), p.instance.clone());
            self.fabrics.push((xz(p.at(), y), f.width, f.depth));
        }
        if let Some(design) = &p.design {
            let root = at(xz(p.at(), 0.), 0.);
            let (mesh, solids) = self
                .crafts
                .instance(design, self.collision_root * root)
                .expect("validated design");
            self.solids.extend_from_slice(&solids);
            let shape = self.room.authored(mesh, root);
            self.room.mark_design(shape);
            self.register_glass(self.prop_solids.len(), shape);
            return;
        }
        let key = ASSETS
            .iter()
            .copied()
            .find(|&a| p.asset == a)
            .expect("validated prop");
        let q = xz(p.at(), 0.);
        let seed = Self::prop_seed(p, self.seed);
        match key {
            "candelabra" => self.stands.push(p.clone()),
            "case" | "gift" => self.loose.push(p.clone()),
            "dragon" => self.dragons.push(crate::dragon::Flight::new(p.at())),
            "pillar" => self.column(p.x, p.z),
            "wall" => {
                let size = vec3(3.08, 3.05, 0.32);
                let panel = p.house && self.bounds.is_some();
                let paint = if panel {
                    TIMBER
                } else {
                    Paint::new(0x406658, p.x, p.z, size.x, 34.)
                };
                if self.fracture(q, size, paint, Mount::Prop(p)).is_none() {
                    self.block(q + Vec3::Y * (size.y * 0.5), size, paint);
                    if panel {
                        self.brass_seam(q);
                    }
                }
            }
            "flowers" => self
                .room
                .flowers(at(q + Vec3::Y * 0.18, 0.), 0.309, 34, seed as usize),
            "arch" => self.arch(p.x, p.z, 1.37, 2.29, 0.823, false),
            "car" => self.car(q, seed),
            "lantern" => {
                self.room.disc(q + Vec3::Y * 1.8, 0.17, 0.46, BULB);
                for h in [1.53, 2.07] {
                    self.room.disc(q + Vec3::Y * h, 0.21, 0.094, GOLD);
                }
                self.light(q + Vec3::Y * 1.8, 2.);
            }
            "obelisk" => {
                self.solid(p.x, p.z, 0.76, 3., 0.76);
                self.room.asset("obelisk", 0, at(q, 0.));
                // Lift the lantern source into the glazed head and spill warm light onto
                // the ballroom side so the shaft, arch jamb, dado and floor read clearly.
                self.light(q + Vec3::Y * 3.16, 1.55);
                let inward = if p.x.abs() > 1. { -p.x.signum() } else { 0. };
                self.lamp(
                    q + vec3(inward * 0.36, 2.86, 0.),
                    WARM * 1.15,
                    vec3(inward * 0.45, -0.89, 0.),
                    5.8,
                    0.62,
                );
            }
            "throne" => {
                self.asset("throne", 0, at(q, 0.));
            }
            // Each remaining entry in the Architect's palette is a Blood
            // recipe. New recipes draw with their own footprint by default.
            _ => {
                assert!(self.asset(key, seed, at(q, 0.)), "Missing scenery: {key}");
                if key == "piano" {
                    self.room.shade(q + Vec3::Y * 0.021, 1.75, 2.15);
                    self.room.shade(
                        q + vec3(0., 0.021, dream_scenery::piano::BENCH_Z),
                        1.05,
                        0.72,
                    );
                    self.lamp(
                        q + vec3(0.21, 2.67, 1.31),
                        vec3(1.85, 0.95, 0.46),
                        -Vec3::Y,
                        5.4,
                        0.76,
                    );
                    // Warm marble floor bounce beneath the piano lifts the legs,
                    // lower case and open lid underside without blowing out the score.
                    self.lamp(
                        q + vec3(0.35, 0.38, 0.78),
                        vec3(0.48, 0.33, 0.21),
                        vec3(-0.25, 0.90, -0.35),
                        4.2,
                        0.90,
                    );
                }
                if key == "fountain" {
                    self.fountains.push(p.at());
                    // Sunk in the basin. It warms the underside of the bowls.
                    self.lamp(
                        q + vec3(0.5, 0.36, 0.4),
                        vec3(1.05, 0.44, 0.13),
                        Vec3::Y,
                        2.4,
                        0.3,
                    );
                }
                if key != "rug"
                    && let Some(f) = dream_scenery::form(key, seed)
                {
                    self.room
                        .shade(q + Vec3::Y * 0.022, f.width * 1.53, f.depth * 1.53);
                }
            }
        }
    }
}

pub fn luggage(b: &mut Batch, root: Mat4, seed: u32) {
    b.asset("suitcase", seed % 6, root);
}
pub fn gift(b: &mut Batch, root: Mat4, seed: u32) {
    let paint = Paint::plain([0x97384b, 0x286467, 0xd7aa8d][seed as usize % 3]);
    for (p, d, m) in [
        (0.25, vec3(0.61, 0.5, 0.57), paint),
        (0.443, vec3(0.632, 0.09, 0.592), paint),
        (0.25, vec3(0.068, 0.51, 0.608), GOLD),
        (0.25, vec3(0.643, 0.512, 0.063), GOLD),
    ] {
        b.put(
            Shape::Block,
            root * transform(Vec3::Y * p, d, Quat::IDENTITY),
            m,
        );
    }
    for s in [-1., 1.] {
        b.put(
            Shape::Gem,
            root * transform(
                vec3(0.067 * s, 0.541, 0.),
                vec3(0.083, 0.035, 0.071),
                Quat::from_rotation_z(s * 0.487),
            ),
            GOLD,
        );
    }
}

#[cfg(test)]
#[path = "chairs_test.rs"]
mod chairs_test;
#[cfg(test)]
#[path = "craft_cache_test.rs"]
mod craft_cache_test;
