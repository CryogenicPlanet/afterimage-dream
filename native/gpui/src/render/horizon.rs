//! A landscape is independent of the editable props and the nav mesh. Keep
//! its geometry across interior revisions and only re-upload for a new site,
//! seed or terrain recipe. Reflections use this same set of instances.
use super::*;
use crate::geometry::{Instance, Paint, rgb};
use dream_scenery::vista::{self, Landscape, Piece, Site};
use rayon::prelude::*;

// The fold acts on vertices. A 265 m rail drawn as one box becomes a
// chord through the world. Quantise segment counts so whole blocks and
// their trim still instance together. Vertical subdivisions also follow
// compression of tall buildings on the inside of a tight turn.
fn course(m: Mat4) -> Shape {
    let count = |a: Vec4| {
        let edge = a.truncate();
        let span = edge.with_y(0.).length().max(edge.y.abs() * 0.38);
        match span {
            ..=1.15 => 1,
            ..=3.7 => 4,
            ..=8. => 8,
            ..=14. => 16,
            ..=29. => 32,
            ..=58. => 64,
            ..=115. => 128,
            ..=200. => 256,
            _ => 384,
        }
    };
    let counts = [m.x_axis, m.y_axis, m.z_axis].map(count);
    if counts == [1; 3] {
        Shape::Block
    } else {
        Shape::Course(counts)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct SkyFrame {
    mood: [f32; 4],
    tint: [f32; 4],
    source: [f32; 4],
    lights: [f32; 4],
    horizon: [f32; 4],
    zenith: [f32; 4],
    clouds: [f32; 4],
    water: [f32; 4],
    foothills: [f32; 4],
    channel: [f32; 4],
    flow: [f32; 4],
    bodies: [[[f32; 4]; 2]; vista::MAX_BODIES],
    shadow: Mat4,
}
impl SkyFrame {
    pub(super) fn new(s: &vista::Sky, landscape: &Landscape, horizon: &Horizon) -> Self {
        let bearing = |a: f32, e: f32, size: f32| {
            let (x, z) = a.to_radians().sin_cos();
            let (y, l) = e.to_radians().sin_cos();
            [x * l, y, -z * l, size * 0.0205]
        };
        let source = bearing(s.azimuth, s.elevation, s.moon);
        let mut axis = Vec4::from_array(source).truncate();
        axis.y = axis.y.max(0.13);
        axis = axis.normalize();
        let up = if axis.y > 0.98 {
            glam::Vec3::Z
        } else {
            glam::Vec3::Y
        };
        let mut state = Self {
            shadow: Mat4::orthographic_rh(-92., 92., -92., 92., 1., 384.)
                * Mat4::look_at_rh(axis * 192., glam::Vec3::ZERO, up),
            mood: [s.daylight, s.haze, s.aurora, s.stars],
            tint: rgb(s.tint),
            lights: rgb(landscape.lights),
            water: rgb(landscape.lake),
            foothills: [
                landscape.relief,
                if horizon.sea.is_some() {
                    landscape.river
                } else {
                    0.
                },
                landscape.town,
                landscape.forest,
            ],
            channel: horizon.channel,
            flow: [landscape.current, landscape.waves, landscape.clarity, 0.],
            horizon: s.horizon.map_or([0.; 4], rgb),
            zenith: s.zenith.map_or([0.; 4], rgb),
            clouds: [s.clouds, s.drift / 360., s.range_yaw / 360., 0.],
            source,
            bodies: Default::default(),
        };
        state.tint[3] = s.ridges;
        state.water[3] = horizon.extent;
        state.lights[3] = s.bodies.len() as f32;
        for (out, b) in state.bodies.iter_mut().zip(&s.bodies) {
            out[0] = bearing(b.azimuth, b.elevation, b.size);
            out[1] = rgb(b.color);
            out[1][3] = if b.rings { 1. } else { 0. };
        }
        state
    }
}

#[path = "spillway.rs"]
mod spillway;
#[path = "townlife.rs"]
mod townlife;
pub(super) use townlife::Passer;
pub(super) mod transfer;
mod visibility;
pub(super) mod water;
use std::collections::VecDeque;
use visibility::Strip;

const MAX_CACHED_HORIZONS: usize = 3;

struct LandChunk {
    indices: Range<u32>,
    bounds: venue::Bounds,
}

fn chunk_indices(part: &mut dream_scenery::Part, range: Range<usize>) -> Vec<LandChunk> {
    let mut chunks = Vec::new();
    let tris = part.indices[range.clone()].as_chunks::<3>().0;
    if tris.is_empty() {
        return chunks;
    }
    let mut tagged: Vec<((bool, i32, i32), [u32; 3])> = Vec::with_capacity(tris.len());
    for &tri in tris {
        let p0 = Vec3::from_array(part.vertices[tri[0] as usize].position);
        let p1 = Vec3::from_array(part.vertices[tri[1] as usize].position);
        let p2 = Vec3::from_array(part.vertices[tri[2] as usize].position);
        let c = (p0 + p1 + p2) * (1. / 3.);
        let max_y = p0.y.max(p1.y).max(p2.y);
        let key = (
            max_y >= -0.5,
            (c.x / 40.).floor() as i32,
            (c.z / 40.).floor() as i32,
        );
        tagged.push((key, tri));
    }
    tagged.sort_by_key(|&(k, _)| k);
    let out = &mut part.indices[range.clone()];
    let mut write = 0usize;
    let mut start = 0usize;
    while start < tagged.len() {
        let key = tagged[start].0;
        let mut end = start;
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        while end < tagged.len() && tagged[end].0 == key {
            let tri = tagged[end].1;
            for i in tri {
                let p = Vec3::from_array(part.vertices[i as usize].position);
                lo = lo.min(p);
                hi = hi.max(p);
                out[write] = i;
                write += 1;
            }
            end += 1;
        }
        let a = (range.start + start * 3) as u32;
        let b = (range.start + end * 3) as u32;
        chunks.push(LandChunk {
            indices: a..b,
            bounds: venue::Bounds::new(lo - 0.12, hi + 0.12),
        });
        start = end;
    }
    chunks
}

struct CachedHorizon {
    key: (u32, Site, Landscape),
    streets: Vec<crate::thoroughfare::Street>,
    lamps: Vec<[f32; 4]>,
    sea: Option<f32>,
    river: Vec<venue::Bounds>,
    river_shape: Option<Shape>,
    spray_active: Option<spillway::Outlets>,
    life_active: Option<townlife::ActiveLife>,
    extent: f32,
    channel: [f32; 4],
    moving: bool,
    pass: LandscapePass,
    layers: Layers,
    meshes: BTreeMap<Shape, Geometry>,
    far_plants: BTreeMap<Shape, Geometry>,
    water_cols: Option<Box<[[f32; 4]]>>,
}

// Each layer has its own pipeline. One program for terrain, water and the
// whole town spills registers on every pixel of the valley. Fronts and trim
// never discard, so a tiled GPU shades only the walls that end up visible.
const LAND: usize = 0;
const FRONT: usize = 1;
const TRIM: usize = 2;
const PIERCED: usize = 3;
const QUAY: usize = 4;
type Layers = [Layer; 5];

#[derive(Default)]
struct Layer {
    strips: Vec<Strip>,
    draws: Instances,
    solid_depth: Vec<bool>,
    // The land is one mesh in two layers: turf first, then every triangle
    // that the paving can reach.
    ground: Option<(Shape, Range<u32>)>,
    ground_chunks: Vec<LandChunk>,
}

// Matches paved_share() in vista.wgsl. Past the last house the quay is too far off
// to resolve a stone.
fn paved(v: &dream_scenery::Vertex) -> bool {
    let [x, _, z] = v.position;
    v.uv[0] < 7.6 && x.abs().max(z.abs()) < 150.
}

// Put the paved triangles behind the turf and return where they start.
fn sort_ground(land: &mut dream_scenery::Part) -> u32 {
    let (mut turf, stone): (Vec<[u32; 3]>, Vec<_>) = (land.indices.as_chunks().0.iter())
        .partition(|t| !t.iter().any(|&i| paved(&land.vertices[i as usize])));
    let start = 3 * turf.len() as u32;
    turf.extend(stone);
    land.indices = turf.into_flattened();
    start
}

// The codes in x are those of township.wgsl.
fn layer([x, y, _, style]: [f32; 4]) -> usize {
    if style == 38. {
        QUAY
    } else if x < 0. || (style != 33. && style != 61.) {
        LAND
    } else if y > 0. && (style == 33. || x >= 1.5) {
        FRONT
    } else if y == 0. && matches!(x as u32, 6 | 7 | 10 | 13..=15) {
        PIERCED
    } else {
        TRIM
    }
}

// A View also owns non-Send room meshes. Only share the immutable
// landscape inputs while the game thread prepares the room.
#[derive(Clone, Copy)]
pub(super) struct LandscapeView<'a> {
    seed: u32,
    site: Site,
    recipe: &'a Landscape,
    streets: &'a [crate::thoroughfare::Street],
    time: f32,
}

impl<'a> LandscapeView<'a> {
    pub(super) fn new(v: &'a View<'_>) -> Self {
        Self {
            seed: v.venue.seed,
            site: v.venue.footprint_site(),
            recipe: &v.environment.landscape,
            streets: &v.foreground.streets,
            time: v.time,
        }
    }
}

pub(super) struct Horizon {
    key: Option<(u32, Site, Landscape)>,
    streets: Vec<crate::thoroughfare::Street>,
    pub(super) lamps: Vec<[f32; 4]>,
    pub sea: Option<f32>,
    pub(super) river: Vec<venue::Bounds>,
    river_shape: Option<Shape>,
    pub(super) spray: spillway::Spillways,
    pub(super) life: townlife::TownLife,
    extent: f32,
    channel: [f32; 4],
    shadow_size: u32,
    moving: bool,
    pass: LandscapePass,
    sun: Option<(Mat4, vista::Bend)>,
    sun_cache: Option<gpu::TextureView>,
    layers: Layers,
    meshes: BTreeMap<Shape, Geometry>,
    far_plants: BTreeMap<Shape, Geometry>,
    water_cols: Option<Box<[[f32; 4]]>>,
    cache: VecDeque<CachedHorizon>,
}
impl Horizon {
    pub(super) fn new(shadow_size: u32) -> Self {
        Self {
            key: None,
            streets: Vec::new(),
            lamps: Vec::new(),
            sea: None,
            river: Vec::new(),
            river_shape: None,
            spray: Default::default(),
            life: Default::default(),
            extent: 0.,
            channel: [0.; 4],
            shadow_size,
            moving: false,
            pass: LandscapePass::General,
            sun: None,
            sun_cache: None,
            layers: Default::default(),
            meshes: BTreeMap::new(),
            far_plants: BTreeMap::new(),
            water_cols: None,
            cache: VecDeque::new(),
        }
    }

    fn save_active(&mut self) {
        let Some(key) = self.key.take() else {
            return;
        };
        if self.cache.len() >= MAX_CACHED_HORIZONS {
            self.cache.pop_front();
        }
        self.cache.push_back(CachedHorizon {
            key,
            streets: std::mem::take(&mut self.streets),
            lamps: std::mem::take(&mut self.lamps),
            sea: self.sea.take(),
            river: std::mem::take(&mut self.river),
            river_shape: self.river_shape.take(),
            spray_active: self.spray.take_active(),
            life_active: self.life.take_active(),
            extent: std::mem::take(&mut self.extent),
            channel: std::mem::take(&mut self.channel),
            moving: self.moving,
            pass: self.pass,
            layers: std::mem::take(&mut self.layers),
            meshes: std::mem::take(&mut self.meshes),
            far_plants: std::mem::take(&mut self.far_plants),
            water_cols: self.water_cols.take(),
        });
    }

    #[cfg(test)]
    fn prepare(&mut self, d: &gpu::Device, q: &gpu::Queue, table: &gpu::Buffer, v: &View<'_>) {
        let scene = LandscapeView::new(v);
        if let Some(vista) = self.resolve(d, q, table, scene) {
            self.build(d, q, table, scene, &vista);
        }
    }

    // Survey misses on the owner of the thread-local terrain cache.
    pub(super) fn resolve(
        &mut self,
        d: &gpu::Device,
        q: &gpu::Queue,
        table: &gpu::Buffer,
        scene: LandscapeView<'_>,
    ) -> Option<std::rc::Rc<vista::Vista>> {
        let LandscapeView {
            seed,
            site,
            recipe,
            streets,
            ..
        } = scene;
        if self
            .key
            .as_ref()
            .is_some_and(|(s, b, l)| *s == seed && *b == site && l == recipe)
            && self.streets == streets
        {
            return None;
        }
        if let Some(pos) = self.cache.iter().rposition(|c| {
            c.key.0 == seed && c.key.1 == site && c.key.2 == *recipe && c.streets == streets
        }) {
            let hit = self.cache.remove(pos).unwrap();
            self.save_active();
            self.key = Some(hit.key);
            self.streets = hit.streets;
            self.lamps = hit.lamps;
            self.sea = hit.sea;
            self.river = hit.river;
            self.river_shape = hit.river_shape;
            self.spray.set_active(hit.spray_active);
            self.life.set_active(hit.life_active);
            self.extent = hit.extent;
            self.channel = hit.channel;
            // valley_depth is shared across layers; always re-render it on swap.
            self.sun = None;
            self.set_moving(d, hit.moving);
            self.pass = hit.pass;
            self.layers = hit.layers;
            self.meshes = hit.meshes;
            self.far_plants = hit.far_plants;
            self.water_cols = hit.water_cols;
            if let Some(cols) = &self.water_cols {
                water::upload(q, table, cols);
            }
            return None;
        }
        match crate::environment::survey(seed, site, recipe) {
            Ok(vista) => Some(vista),
            Err(reason) => {
                eprintln!("Invalid landscape: {reason}");
                None
            }
        }
    }

    pub(super) fn build(
        &mut self,
        d: &gpu::Device,
        q: &gpu::Queue,
        table: &gpu::Buffer,
        scene: LandscapeView<'_>,
        vista: &vista::Vista,
    ) {
        let LandscapeView {
            seed,
            site,
            recipe,
            streets,
            time,
        } = scene;
        let reused: BTreeMap<Shape, Geometry> = self
            .meshes
            .iter()
            .filter(|(shape, _)| !matches!(shape, Shape::Craft(..)))
            .map(|(&shape, g)| (shape, g.clone_primitive()))
            .collect();
        self.save_active();
        self.meshes = reused;
        self.sun = None;
        let mut moving = false;
        self.key = Some((seed, site, recipe.clone()));
        // Overlap panorama extension and water-column baking; both only read
        // the immutable Vista.
        let ((mut land, river, river_bounds, outskirts), water_cols) = rayon::join(
            || {
                let (land, river) = vista.panorama(seed, recipe);
                let outskirts = vista.outskirts(seed, recipe, &land);
                let river_bounds = reflections::river_bounds(&river, recipe.waves);
                (land, river, river_bounds, outskirts)
            },
            || (!vista.water.parts.is_empty()).then(|| water::columns(vista)),
        );
        self.water_cols = water_cols.map(|cols| {
            water::upload(q, table, &cols);
            cols.into_boxed_slice()
        });
        self.sea = vista
            .water
            .parts
            .first()
            .and_then(|m| m.vertices.first())
            .map(|v| v.position[1]);
        // Continue the quay at the centre of the mesh's 82–126 m fade.
        self.channel = [
            recipe.river_at(seed, site, -104.).0,
            recipe.river_at(seed, site, 104.).0,
            self.sea.unwrap_or(-site.drop),
            (recipe.seed.unwrap_or(seed) % 1024) as f32,
        ];
        // Carry an open sea through the horizon. A stream that just
        // intersects the far edge should still end in foothills.
        self.extent = self.sea.map_or(0., |level| {
            let (wet, total) = vista.land.parts[0]
                .vertices
                .iter()
                .filter(|v| {
                    let [x, _, z] = v.position;
                    x * x + z * z > 105. * 105.
                })
                .fold((0usize, 0usize), |(wet, total), v| {
                    (wet + usize::from(v.position[1] < level), total + 1)
                });
            ((wet as f32 / total.max(1) as f32 - 0.22) * 1.87).clamp(0., 1.)
        });
        let mut objects = Batch::default();
        streets.clone_into(&mut self.streets);
        self.spray.prepare(d, vista, scene, &mut objects);
        self.life.prepare(d, vista, &land, scene);
        crate::thoroughfare::curbs(vista, &self.streets, time, &mut objects);
        self.lamps =
            crate::thoroughfare::lamps(vista, &self.streets, time, recipe.lights, &mut objects);
        crate::thoroughfare::galleries(vista, &self.streets, site.center, time, &mut objects);
        self.river = river_bounds;
        let turf = sort_ground(&mut land.parts[0]);
        let end_ground = land.parts[0].indices.len();
        let turf_chunks = chunk_indices(&mut land.parts[0], 0..turf as usize);
        let quay_chunks = chunk_indices(&mut land.parts[0], turf as usize..end_ground);
        let ends = turf..end_ground as u32;
        objects.painted(
            land,
            Mat4::IDENTITY,
            Paint::new(
                recipe.ground,
                if recipe.fields.town.is_empty() {
                    recipe.town
                } else {
                    1.
                },
                0.,
                0.,
                35.,
            ),
        );
        self.river_shape = (!river.parts.is_empty()).then(|| {
            let s = objects.register_opaque(river);
            objects.put(s, Mat4::IDENTITY, Paint::new(recipe.lake, 0., 0., 0., 36.));
            s
        });
        let mut trees: [Vec<Instance>; 21] = Default::default();
        for i in &vista.instances {
            if matches!(i.piece, Piece::Reed(_))
                && self
                    .streets
                    .iter()
                    .any(|s| s.covers(glam::vec2(i.transform.w_axis.x, i.transform.w_axis.z), 0.24))
            {
                continue;
            }
            moving |= i.motion[2] != 0. || i.motion[3] != 0.;
            let (shape, x, y, style) = match i.piece {
                Piece::Glass { columns, floors } => {
                    (Shape::Block, columns as f32, floors as f32, 61.)
                }
                Piece::Wall { columns, floors } => (
                    Shape::Block,
                    columns as f32 + i.course[0],
                    floors as f32 + i.course[1],
                    33.,
                ),
                Piece::Cedar { .. } => (Shape::Block, i.course[0], i.course[1], 95.),
                Piece::Deck | Piece::Stone => (Shape::Block, i.course[0], i.course[1], 38.),
                Piece::Iron => (Shape::Block, i.course[0], -i.course[1].max(1.), 33.),
                Piece::Post if i.course != [0.; 2] => {
                    (Shape::Cylinder, i.course[0], i.course[1], 33.)
                }
                Piece::Post => (Shape::Cylinder, 0., -1., 33.),
                Piece::Lantern => (Shape::Block, 1., 0., 39.),
                Piece::Cornice => (Shape::Block, i.course[0], 0., 33.),
                Piece::Roof => (Shape::Roof, i.course[0].max(1.), 0., 33.),
                Piece::Spire => {
                    let bare = i.course[0] == 0.;
                    (Shape::Cone, i.course[0], if bare { -1. } else { 0. }, 33.)
                }
                Piece::Light => (Shape::Block, 0., 0., 39.),
                Piece::Pine(id) | Piece::Broadleaf(id) | Piece::Reed(id) | Piece::Rock(id) => {
                    let p = i.transform.w_axis;
                    let close = (glam::vec2(p.x, p.z) - site.center)
                        .abs()
                        .cmplt(site.half + glam::Vec2::splat(29.))
                        .all();
                    let (offset, variant) = match i.piece {
                        Piece::Pine(_) => (if close { 0 } else { 3 }, 0.),
                        Piece::Broadleaf(_) => (if close { 6 } else { 9 }, 1.),
                        Piece::Rock(_) => (12, 2.),
                        Piece::Reed(3..) => (15, 4.),
                        Piece::Reed(_) => (15, 3.),
                        _ => unreachable!(),
                    };
                    let sway = close || matches!(i.piece, Piece::Reed(3..));
                    trees[id as usize + offset].push(Instance {
                        transform: i.transform,
                        tint: rgb(i.color),
                        params: [if sway { 1. } else { 0. }, variant, i.seed, 37.],
                        motion: i.motion,
                    });
                    continue;
                }
            };
            let transform = if i.piece == Piece::Post {
                i.transform * Mat4::from_scale(glam::vec3(0.5, 1., 0.5))
            } else {
                i.transform
            };
            objects.moving(
                if shape == Shape::Block {
                    course(transform)
                } else {
                    shape
                },
                transform,
                Paint::new(i.color, x, y, i.seed, style),
                i.motion,
            );
        }
        furnish(&outskirts, recipe, &mut objects);
        self.far_plants.clear();
        for (id, group) in trees.into_iter().enumerate() {
            if group.is_empty() {
                continue;
            }
            let v = (id % 3) as u8;
            let shape = match id {
                0..=2 => vista::pine(v),
                3..=5 => vista::far_pine(v),
                6..=11 => vista::broadleaf(v, id >= 9),
                12..=14 => vista::outcrop(v),
                _ => vista::sedge((id - 15) as u8),
            };
            let key = objects.register_opaque(shape);
            objects.opaque.insert(key, group);
            if (15..=17).contains(&id) {
                let simple = objects.register_opaque(vista::far_sedge(v));
                self.far_plants
                    .insert(key, Geometry::new(d, simple, &objects, false));
            }
        }
        for group in &vista.assemblies {
            let mut model = group.model.clone();
            // The distance pass uses tinted reflective glass, so the entire
            // assembly can share a depth-writing instance and shadow pass.
            for part in &mut model.parts {
                if part.color[3] < 0.999 {
                    part.metal = part.metal.max(0.63);
                    part.roughness = 0.14;
                    part.color[3] = 1.;
                }
                part.material.clear();
            }
            let instances = group
                .anchors
                .iter()
                .map(|a| {
                    moving |= a.bob != 0. || a.spin != 0.;
                    Instance {
                        transform: a.transform,
                        // The -2 tint mode retains the brightness of each material.
                        tint: a.color.map_or([1.; 4], rgb),
                        params: [if a.color.is_some() { -2. } else { 0. }, 0., 0., 60.],
                        motion: [a.transform.w_axis.x, a.transform.w_axis.z, a.spin, a.bob],
                    }
                })
                .collect();
            objects.repeated(model, instances);
        }
        // Drop per-landscape Craft GPU buffers and unused primitives; keep
        // procedural primitives reused by the incoming scene.
        let mut batches: [Batch; 5] = Default::default();
        for (&shape, rows) in &mut objects.opaque {
            for row in rows.extract_if(.., |row| layer(row.params) != LAND) {
                let town = &mut batches[layer(row.params)].opaque;
                town.entry(shape).or_default().push(row);
            }
        }
        objects.opaque.retain(|_, rows| !rows.is_empty());
        let (&shape, row) = (objects.opaque.iter())
            .find(|(_, rows)| rows[0].params[3] == 35.)
            .unwrap();
        self.layers[LAND].ground = Some((shape, 0..ends.start));
        self.layers[LAND].ground_chunks = turf_chunks;
        self.layers[QUAY].ground = (!ends.is_empty()).then_some((shape, ends));
        self.layers[QUAY].ground_chunks = if self.layers[QUAY].ground.is_some() {
            batches[QUAY].opaque.insert(shape, row.clone());
            quay_chunks
        } else {
            Vec::new()
        };
        batches[LAND] = objects;
        self.meshes.retain(|shape, _| {
            !matches!(shape, Shape::Craft(..))
                && (*shape == Shape::Block || batches.iter().any(|b| b.opaque.contains_key(shape)))
        });
        self.meshes
            .entry(Shape::Block)
            .or_insert_with(|| Geometry::new(d, Shape::Block, &batches[LAND], false));
        for (id, (layer, batch)) in self.layers.iter_mut().zip(&mut batches).enumerate() {
            // The draw order inside one opaque recipe may be chosen once. Static
            // instances stay in front of their moving siblings in the buffer.
            sort_buckets(&mut batch.opaque, moving);
            layer.draws.upload(d, q, &mut self.meshes, batch);
            layer.strips = layer
                .draws
                .draws
                .iter()
                .map(|(shape, range)| {
                    let group = &batch.opaque[shape];
                    let bounds = if !by_cell(*shape, group) {
                        None
                    } else if self.far_plants.contains_key(shape) {
                        // Include the wider silhouette of the distance mesh.
                        Some(Piece::Reed(0).size())
                    } else if matches!(shape, Shape::Cylinder | Shape::Cone) {
                        Some((Vec3::ZERO, Vec3::new(1., 0.5, 1.)))
                    } else {
                        batch.bounds(*shape)
                    };
                    Strip::new(group, range.clone(), bounds)
                })
                .collect();
            layer.solid_depth = layer
                .draws
                .draws
                .iter()
                .map(|(_, range)| {
                    id != PIERCED
                        && layer.draws.scratch[range.start as usize..range.end as usize]
                            .iter()
                            .all(|i| {
                                i.params[0] >= 0.
                                    && matches!(
                                        i.params[3].round_ties_even() as u32,
                                        33 | 35 | 36 | 38 | 39 | 61 | 95
                                    )
                            })
                })
                .collect();
        }
        self.pass = LandscapePass::from_meshes(&self.layers[LAND].draws.scratch);
        self.set_moving(d, moving);
    }

    // A swap always invalidates the sun projection. The static casters of
    // every animated landscape can therefore reuse one depth texture.
    fn set_moving(&mut self, d: &gpu::Device, moving: bool) {
        self.moving = moving;
        if moving && self.sun_cache.is_none() {
            let size = self.shadow_size;
            self.sun_cache = Some(
                target(d, size, size, pipeline::VALLEY_DEPTH, Tex::COPY_SRC)
                    .create_view(&Default::default()),
            );
        } else if !moving && !self.cache.iter().any(|layer| layer.moving) {
            self.sun_cache = None;
        }
    }

    pub(super) fn resize_shadow(&mut self, d: &gpu::Device, size: u32) {
        if self.shadow_size != size {
            self.shadow_size = size;
            self.sun = None;
            self.sun_cache = None;
            self.set_moving(d, self.moving);
        }
    }
    pub(super) fn sun_changed(&mut self, sky: SkyFrame, bend: vista::Bend) -> bool {
        let image = (sky.shadow, bend);
        self.sun.replace(image) != Some(image)
    }
    pub(super) fn shadow(
        &self,
        cmd: &mut gpu::CommandEncoder,
        out: &gpu::TextureView,
        changed: bool,
        pipeline: &gpu::RenderPipeline,
        bindings: &gpu::BindGroup,
        times: &mut gpu_profile::Passes,
    ) {
        let shadow_planes = self.sun.map(|(vp, _)| {
            let [x, y, z, w] = [vp.row(0), vp.row(1), vp.row(2), vp.row(3)];
            [w + x, w - x, w + y, w - y, z, w - z, Vec4::W]
        });
        let mut render = |cmd: &mut gpu::CommandEncoder, target: &gpu::TextureView, moving| {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                timestamp_writes: times.render(if moving {
                    "moving_shadow"
                } else {
                    "valley_shadow"
                }),
                label: Some(if moving {
                    "Moving shadows"
                } else {
                    "Valley shadows"
                }),
                color_attachments: &[],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: target,
                    depth_ops: Some(gpu::Operations {
                        load: if moving {
                            gpu::LoadOp::Load
                        } else {
                            gpu::LoadOp::Clear(1.)
                        },
                        store: gpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            r.set_pipeline(pipeline);
            r.set_bind_group(0, bindings, &[]);
            for (id, layer) in self.layers.iter().enumerate() {
                if id == TRIM {
                    continue;
                }
                self.draw_layer(layer, &mut r, None, shadow_planes.as_ref(), moving, false);
            }
        };
        let stationary = self.sun_cache.as_ref().filter(|_| self.moving);
        if changed {
            render(cmd, stationary.unwrap_or(out), false);
        }
        if let Some(depth) = stationary {
            debug_assert_eq!(depth.texture().format(), out.texture().format());
            debug_assert_eq!(depth.texture().size(), out.texture().size());
            cmd.copy_texture_to_texture(
                depth.texture().as_image_copy(),
                out.texture().as_image_copy(),
                out.texture().size(),
            );
            render(cmd, out, true);
        }
    }
    pub(super) fn pipeline<'a>(&self, p: &'a Pipelines, streets: bool) -> &'a gpu::RenderPipeline {
        // Uniforms are live even when an invalid survey leaves the previous geometry in place.
        match self.pass.for_view(streets, !self.lamps.is_empty()) {
            LandscapePass::General => &p.opaque[0],
            LandscapePass::Street => &p.landscape,
            LandscapePass::Open => &p.open_landscape,
        }
    }
    pub(super) fn draw_depth(
        &self,
        r: &mut gpu::RenderPass,
        view: &venue::Frustum,
        reflection: bool,
    ) {
        let bend = view.bend;
        for (id, layer) in self.layers.iter().enumerate() {
            if id == PIERCED {
                continue;
            }
            let Some(buffer) = &layer.draws.buffer else {
                continue;
            };
            r.set_vertex_buffer(1, buffer.slice(..));
            for (((shape, range), strip), &solid) in layer
                .draws
                .draws
                .iter()
                .zip(&layer.strips)
                .zip(&layer.solid_depth)
            {
                if !solid || (reflection && *shape == Shape::Cylinder) {
                    continue;
                }
                if self.river_shape == Some(*shape) {
                    if !self.river.iter().any(|&b| view.sees_horizon(b)) {
                        continue;
                    }
                } else if layer.ground.as_ref().is_some_and(|(g, _)| g == shape)
                    && !layer.ground_chunks.is_empty()
                {
                    let m = &self.meshes[shape];
                    let mut bound = false;
                    let mut run: Option<Range<u32>> = None;
                    for chunk in &layer.ground_chunks {
                        if !view.sees_horizon(chunk.bounds) {
                            continue;
                        }
                        if let Some(span) = &mut run {
                            if span.end == chunk.indices.start {
                                span.end = chunk.indices.end;
                                continue;
                            }
                            if !bound {
                                m.bind(r);
                                bound = true;
                            }
                            r.draw_indexed(span.clone(), 0, range.clone());
                        }
                        run = Some(chunk.indices.clone());
                    }
                    if let Some(span) = run {
                        if !bound {
                            m.bind(r);
                        }
                        r.draw_indexed(span, 0, range.clone());
                    }
                    continue;
                }
                let m = if bend.bend[2] == 0. && matches!(shape, Shape::Course(_)) {
                    &self.meshes[&Shape::Block]
                } else {
                    &self.meshes[shape]
                };
                let faces = match &layer.ground {
                    Some((ground, faces)) if ground == shape => faces.clone(),
                    _ => 0..m.n,
                };
                let mut bound = false;
                strip.visible_in(view, false, None, |indices, _| {
                    if !bound {
                        m.bind(r);
                        bound = true;
                    }
                    r.draw_indexed(faces.clone(), 0, indices);
                });
            }
        }
    }
    // The caller has set the pipeline of the land.
    pub(super) fn draw(
        &self,
        r: &mut gpu::RenderPass,
        view: &venue::Frustum,
        p: &Pipelines,
        reflection: bool,
    ) {
        let clipped = usize::from(view.planes[6] != Vec4::W);
        for (id, layer) in self.layers.iter().enumerate() {
            match id {
                FRONT => r.set_pipeline(&p.town_front[clipped]),
                TRIM => r.set_pipeline(&p.town_trim[clipped]),
                PIERCED => r.set_pipeline(&p.town_pierced),
                QUAY => r.set_pipeline(&p.quay[clipped]),
                _ => {}
            }
            self.draw_layer(layer, r, Some(view), None, false, reflection);
        }
    }
    fn draw_layer(
        &self,
        layer: &Layer,
        r: &mut gpu::RenderPass,
        view: Option<&venue::Frustum>,
        shadow_planes: Option<&[Vec4; 7]>,
        moving: bool,
        reflection: bool,
    ) {
        let Some(buffer) = &layer.draws.buffer else {
            return;
        };
        r.set_vertex_buffer(1, buffer.slice(..));
        let planes = view.map(|v| &v.planes).or(shadow_planes);
        let bend = view.map_or_else(|| self.sun.map(|(_, b)| b).unwrap_or_default(), |v| v.bend);
        for ((shape, range), strip) in layer.draws.draws.iter().zip(&layer.strips) {
            if shadow_planes.is_some() && self.river_shape == Some(*shape) {
                continue;
            }
            if reflection {
                // Skip thin distant city lamp posts (Cylinder) and low riverbank
                // reeds/rocks in the half-res blurred floor reflection.
                if *shape == Shape::Cylinder {
                    continue;
                }
                let first = layer.draws.scratch[range.start as usize];
                if visibility::vegetation(&first)
                    && matches!(first.params[1].round_ties_even() as u32, 2..=4)
                {
                    continue;
                }
            }
            if let Some(frustum) = view {
                if self.river_shape == Some(*shape) {
                    if !self.river.iter().any(|&b| frustum.sees_horizon(b)) {
                        continue;
                    }
                } else if layer.ground.as_ref().is_some_and(|(g, _)| g == shape)
                    && !layer.ground_chunks.is_empty()
                {
                    let m = &self.meshes[shape];
                    let mut bound = false;
                    let mut run: Option<Range<u32>> = None;
                    for chunk in &layer.ground_chunks {
                        if !frustum.sees_horizon(chunk.bounds) {
                            continue;
                        }
                        if let Some(span) = &mut run {
                            if span.end == chunk.indices.start {
                                span.end = chunk.indices.end;
                                continue;
                            }
                            if !bound {
                                m.bind(r);
                                bound = true;
                            }
                            r.draw_indexed(span.clone(), 0, range.clone());
                        }
                        run = Some(chunk.indices.clone());
                    }
                    if let Some(span) = run {
                        if !bound {
                            m.bind(r);
                        }
                        r.draw_indexed(span, 0, range.clone());
                    }
                    continue;
                }
            } else if let Some(sp) = shadow_planes
                && layer.ground.as_ref().is_some_and(|(g, _)| g == shape)
                && !layer.ground_chunks.is_empty()
            {
                let m = &self.meshes[shape];
                let mut bound = false;
                let mut run: Option<Range<u32>> = None;
                for chunk in &layer.ground_chunks {
                    let (center, extent) = bend.bounds(chunk.bounds.center, chunk.bounds.extent);
                    let c = center.extend(1.);
                    if sp
                        .iter()
                        .any(|p| p.dot(c) + p.truncate().abs().dot(extent) < 0.)
                    {
                        continue;
                    }
                    if let Some(span) = &mut run {
                        if span.end == chunk.indices.start {
                            span.end = chunk.indices.end;
                            continue;
                        }
                        if !bound {
                            m.bind(r);
                            bound = true;
                        }
                        r.draw_indexed(span.clone(), 0, range.clone());
                    }
                    run = Some(chunk.indices.clone());
                }
                if let Some(span) = run {
                    if !bound {
                        m.bind(r);
                    }
                    r.draw_indexed(span, 0, range.clone());
                }
                continue;
            }
            let m = if bend.bend[2] == 0. && matches!(shape, Shape::Course(_)) {
                &self.meshes[&Shape::Block]
            } else {
                &self.meshes[shape]
            };
            let simple = self.far_plants.get(shape);
            let detail = simple.and_then(|_| {
                if reflection || shadow_planes.is_some() {
                    Some(Vec4::W)
                } else {
                    view.map(|v| v.detail_plane(0.021))
                }
            });
            let mut bound = None;
            let submit = |indices: Range<u32>, far: bool| {
                let mesh = if far { simple.unwrap() } else { m };
                if bound != Some(far) {
                    mesh.bind(r);
                    bound = Some(far);
                }
                let faces = match &layer.ground {
                    Some((ground, faces)) if ground == shape => faces.clone(),
                    _ => 0..mesh.n,
                };
                r.draw_indexed(faces, 0, indices);
            };
            if let Some(frustum) = view {
                strip.visible_in(frustum, moving, detail, submit);
            } else {
                strip.visible(planes, bend, moving, detail, submit);
            }
        }
    }
}

// Pick once for a complete horizon, including receivers that are not in
// the current camera. The choice follows the draw buffers through the cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LandscapePass {
    General,
    Street,
    Open,
}

impl LandscapePass {
    fn from_meshes(rows: &[Instance]) -> Self {
        let mut streets = false;
        for row in rows {
            if !landscape_finish(row) {
                return Self::General;
            }
            streets |= (83.0..=85.0).contains(&row.params[3]);
        }
        if streets { Self::Street } else { Self::Open }
    }

    fn for_view(self, streets: bool, lamps: bool) -> Self {
        if self == Self::Open && (streets || lamps) {
            Self::Street
        } else {
            self
        }
    }
}

/// Motion tag for a cabin that shuttles along the other three components.
/// Matches SHUTTLE in hotel.wgsl.
const SHUTTLE: f32 = -5.;
/// Tags from here down number the legs of the far road. Matches hotel.wgsl.
const LEGS: f32 = -16.;

/// The far hillsides. Birds and cabins move in the vertex shader and cast no
/// shadow, so they never make the valley's shadow map a moving one.
fn furnish(o: &vista::Outskirts, recipe: &Landscape, objects: &mut Batch) {
    let row = |transform, tint, params, motion| Instance {
        transform,
        tint,
        params,
        motion,
    };
    let solid = [0., 0., 0., 60.];
    let lamp = [0., 0., 0., 39.];
    let warm = rgb(recipe.lights);
    objects.repeated(
        vista::spruce(),
        (o.spruces.iter())
            .map(|&(m, r)| row(m, rgb(recipe.leaves), [0., 5., r, 37.], [0.; 4]))
            .collect(),
    );
    let [body, panes] = vista::farmhouse();
    let still = |m: &(Mat4, f32), tint, params| row(m.0, tint, params, [0.; 4]);
    objects.repeated(
        body,
        o.houses.iter().map(|h| still(h, [1.; 4], solid)).collect(),
    );
    let lit = o.houses.iter().filter(|h| h.1 > 0.);
    // A pane is dimmer than a bare bulb.
    let pane = warm.map(|c| c * 0.62);
    objects.repeated(panes, lit.map(|h| still(h, pane, lamp)).collect());
    for &(p, size) in &o.lamps {
        let m = Mat4::from_translation(p) * Mat4::from_scale(glam::Vec3::splat(0.34 * size));
        objects.moving(Shape::Block, m, Paint(warm, lamp), [0.; 4]);
    }
    // One car climbs the road and another comes down after it.
    let n = o.road.len().min(60);
    let up = o.road[..n].iter().map(|&(a, b)| (a, b));
    let down = o.road[..n].iter().rev().map(|&(a, b)| (b, a));
    for (first, legs) in [(0, up.collect::<Vec<_>>()), (64, down.collect())] {
        for (i, (a, b)) in legs.into_iter().enumerate() {
            let size = 140. / a.length().max(140.);
            let way = b - a;
            let turn = glam::Quat::from_rotation_y(way.x.atan2(way.z));
            let tag = way.extend(LEGS - (first + i) as f32).into();
            for (x, z, colour) in [
                (-0.8, 2.2, [2.6, 2.4, 2.0, 1.]),
                (0.8, 2.2, [2.6, 2.4, 2.0, 1.]),
                (-0.8, -2.2, [0.9, 0.05, 0.03, 1.]),
                (0.8, -2.2, [0.9, 0.05, 0.03, 1.]),
            ] {
                let m = Mat4::from_scale_rotation_translation(
                    glam::Vec3::splat(0.55 * size),
                    turn,
                    a + turn * glam::vec3(x, 0., z) * size,
                );
                objects.moving(Shape::Block, m, Paint(colour, lamp), tag);
            }
        }
    }
    let iron = rgb(0x1c1a20);
    for &m in o.pylons.iter().chain(&o.cable) {
        objects.moving(Shape::Block, m, Paint(iron, solid), [0.; 4]);
    }
    let [shell, glow] = vista::gondola();
    let cabins = |tint, params| {
        (o.cabins.iter())
            .map(|c| {
                let along = c.travel;
                let m = Mat4::from_scale_rotation_translation(
                    glam::Vec3::splat(c.size),
                    glam::Quat::from_rotation_y(along.x.atan2(along.z)),
                    c.base,
                );
                row(m, tint, params, along.extend(SHUTTLE).into())
            })
            .collect()
    };
    objects.repeated(shell, cabins([1.; 4], solid));
    objects.repeated(glow, cabins(pane, lamp));
    objects.repeated(
        vista::bird(),
        o.birds
            .iter()
            .map(|&(m, motion)| row(m, [1.; 4], solid, motion))
            .collect(),
    );
}

// Match building() and horizonColour(). A painted landmark always forces
// style 60. Other negative modes inherit a finish from individual vertices.
fn landscape_finish(i: &Instance) -> bool {
    let [kind, _, _, style] = i.params;
    (i.motion[3] >= 0. || i.motion[3] == SHUTTLE || i.motion[3] <= LEGS)
        && (style == 60.
            || (kind >= 0.
                && style.fract() == 0.
                && matches!(style as u32, 35..=37 | 39 | 83..=85 | 95)))
}

fn by_cell(shape: Shape, set: &[Instance]) -> bool {
    matches!(
        shape,
        Shape::Block | Shape::Course(_) | Shape::Roof | Shape::Cylinder | Shape::Cone
    ) || set.first().is_some_and(visibility::vegetation)
}

fn sort_buckets(opaque: &mut BTreeMap<Shape, Vec<Instance>>, moving: bool) {
    let mut buckets: Vec<_> = opaque
        .iter_mut()
        .filter_map(|(&shape, set)| {
            let by_cell = by_cell(shape, set);
            (set.len() > 1 && (by_cell || moving)).then_some((by_cell, set))
        })
        .collect();
    let sort_bucket = |(by_cell, set): &mut (bool, &mut Vec<Instance>)| {
        if *by_cell {
            if set.len() >= 2048 {
                set.par_sort_by_key(|i| (visibility::animated(i), visibility::cell(i)));
            } else {
                set.sort_by_key(|i| (visibility::animated(i), visibility::cell(i)));
            }
        } else {
            set.sort_by_key(visibility::animated);
        }
    };
    if buckets.iter().map(|(_, s)| s.len()).sum::<usize>() >= 1024 {
        buckets.par_iter_mut().for_each(sort_bucket);
    } else {
        buckets.iter_mut().for_each(sort_bucket);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{vec2, vec3};

    #[test]
    fn landscape_pipeline_requires_a_known_outdoor_finish() {
        let mut row = Instance {
            transform: Mat4::IDENTITY,
            tint: [1.; 4],
            params: [0., 0., 0., 0.],
            motion: [0.; 4],
        };
        for style in [35., 36., 37., 39., 60., 83., 84., 85., 95.] {
            row.params[3] = style;
            assert!(landscape_finish(&row));
        }
        for style in [1., 31., 33., 34., 36.5, 38., 61., 62., 86., 123., f32::NAN] {
            row.params[3] = style;
            assert!(!landscape_finish(&row));
        }
        row.params = [-2., 0., 0., 60.];
        assert!(landscape_finish(&row));
        row.params[3] = 35.;
        assert!(!landscape_finish(&row));
        row.params[0] = 0.;
        row.motion[3] = -2.;
        assert!(!landscape_finish(&row));
    }

    #[test]
    fn bare_landscape_keeps_street_receivers_lamps_and_unknown_finishes_on_their_own_paths() {
        let row = |style| Instance {
            transform: Mat4::IDENTITY,
            tint: [1.; 4],
            params: [0., 0., 0., style],
            motion: [0.; 4],
        };
        let plain = LandscapePass::from_meshes(&[row(35.), row(36.), row(37.)]);
        assert_eq!(plain.for_view(false, false), LandscapePass::Open);
        assert_eq!(plain.for_view(true, false), LandscapePass::Street);
        assert_eq!(plain.for_view(false, true), LandscapePass::Street);
        for style in [83., 84., 85.] {
            let trim = LandscapePass::from_meshes(&[row(35.), row(style)]);
            assert_eq!(trim.for_view(false, false), LandscapePass::Street);
        }
        let unknown = LandscapePass::from_meshes(&[row(83.), row(101.)]);
        assert_eq!(unknown.for_view(true, true), LandscapePass::General);
    }

    #[test]
    fn a_folded_rail_follows_the_same_curve_as_the_carriage() {
        let site = Site::new(vec2(0., 0.), vec2(22., 14.), 11.85);
        let m = Mat4::from_scale(vec3(0.112, 0.159, 265.4));
        let Shape::Course([1, 1, n]) = course(m) else {
            panic!("missing rail segments")
        };
        let mesh = Mesh::make(course(m), &Batch::default());
        assert!(mesh.vertices.len() >= n as usize * 8);
        for radius in [8., 18., 50.] {
            let bend = vista::Fold {
                radius,
                ..Default::default()
            }
            .bend(site, 1.);
            let point = |j: f32| bend.point(m.transform_point3(vec3(0., 0., j / n as f32 - 0.5)));
            for j in 0..n {
                let i = j as f32;
                let chord = (point(i) + point(i + 1.)) * 0.5;
                assert!(chord.distance(point(i + 0.5)) < 0.009);
            }
        }
    }

    #[test]
    fn horizon_prepare_matches_baseline_and_retains_reused_primitives() {
        use crate::game::Game;

        let instance = gpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&gpu::RequestAdapterOptions {
            power_preference: gpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .unwrap();
        let (d, q) = pollster::block_on(adapter.request_device(&gpu::DeviceDescriptor {
            label: Some("landfirst"),
            ..Default::default()
        }))
        .unwrap();
        let table = water::buffer(&d);

        let mut hotel = Game::new(613998).unwrap();
        hotel.start();
        let mut rail = Game::new(613998).unwrap();
        rail.start();
        rail.mood.environment = crate::environment::Environment::profile("rail").clone();
        let mut cons = Game::new(613998).unwrap();
        cons.start();
        cons.mood.environment = crate::environment::Environment::profile("conservatory").clone();
        let mut edited = Game::new(613998).unwrap();
        edited.start();
        edited.rule("sculpt(0,-50,14,4)", 0).unwrap();

        let (v_hotel, v_rail, v_cons, v_ed) =
            (hotel.view(), rail.view(), cons.view(), edited.view());

        let mut hor = Horizon::new(SHADOW_SIZE);
        hor.prepare(&d, &q, &table, &v_hotel);
        assert_eq!(hor.pass, LandscapePass::Open);
        let hotel_draws = hor.layers[LAND].draws.draws.clone();
        let hotel_bytes = bytemuck::cast_slice::<_, u8>(&hor.layers[LAND].draws.scratch).to_vec();
        let hotel_sea = hor.sea;
        let hotel_channel = hor.channel;
        let hotel_extent = hor.extent;
        let hotel_lamps = hor.lamps.clone();
        let block_buf = hor.meshes[&Shape::Block].v.clone();
        let hotel_craft_bufs: Vec<_> = hor
            .meshes
            .iter()
            .filter(|(k, _)| matches!(k, Shape::Craft(..)))
            .map(|(_, g)| g.v.clone())
            .collect();
        assert!(!hotel_craft_bufs.is_empty());

        // Switching layers retains shared primitive buffers (e.g. Shape::Block)
        // and replaces every per-landscape Craft buffer without keeping unused primitives.
        hor.prepare(&d, &q, &table, &v_rail);
        assert_eq!(hor.meshes[&Shape::Block].v, block_buf);
        for (k, g) in &hor.meshes {
            if matches!(k, Shape::Craft(..)) {
                assert!(!hotel_craft_bufs.contains(&g.v));
            }
            assert!(
                *k == Shape::Block
                    || hor
                        .layers
                        .iter()
                        .flat_map(|l| &l.draws.draws)
                        .any(|(shape, _)| shape == k),
                "stale unused mesh retained: {k:?}"
            );
        }

        // Switching through conservatory and an edited landscape and back to hotel
        // must reproduce identical draws, instance bytes and scalar metadata.
        hor.prepare(&d, &q, &table, &v_cons);
        assert_eq!(hor.meshes[&Shape::Block].v, block_buf);
        hor.prepare(&d, &q, &table, &v_ed);
        assert_ne!(
            bytemuck::cast_slice::<_, u8>(&hor.layers[LAND].draws.scratch),
            hotel_bytes.as_slice()
        );
        hor.prepare(&d, &q, &table, &v_hotel);
        assert_eq!(hor.meshes[&Shape::Block].v, block_buf);
        assert_eq!(hor.pass, LandscapePass::Open);
        assert_eq!(hor.layers[LAND].draws.draws, hotel_draws);
        assert_eq!(
            bytemuck::cast_slice::<_, u8>(&hor.layers[LAND].draws.scratch),
            hotel_bytes.as_slice()
        );
        assert_eq!(hor.sea, hotel_sea);
        assert_eq!(hor.channel, hotel_channel);
        assert_eq!(hor.extent, hotel_extent);
        assert_eq!(hor.lamps, hotel_lamps);

        // Start directly in Balanced, leave a moving landmark suspended,
        // change quality, then wake into it with the same depth format.
        let mut moving = Game::new(613998).unwrap();
        moving.start();
        moving
            .rule(
                "landmark('Beacon',-18,-55,2,[box('stone',[0,2.5,0],[1.5,5,.5],0)],{spin:9})",
                0,
            )
            .unwrap();
        let low = practicals::Atlas::new(0).valley();
        let medium = practicals::Atlas::new(1).valley();
        let mut scene = Horizon::new(medium);
        let check = |h: &Horizon, size| {
            assert!(h.moving && h.pass != LandscapePass::General);
            let texture = h.sun_cache.as_ref().unwrap().texture();
            assert_eq!(texture.format(), pipeline::VALLEY_DEPTH);
            assert_eq!([texture.width(), texture.height()], [size, size]);
        };
        scene.prepare(&d, &q, &table, &moving.view());
        check(&scene, medium);
        let cached = scene.sun_cache.as_ref().unwrap().texture().clone();
        scene.prepare(&d, &q, &table, &v_hotel);
        assert!(!scene.moving);
        scene.prepare(&d, &q, &table, &moving.view());
        check(&scene, medium);
        assert_eq!(scene.sun_cache.as_ref().unwrap().texture(), &cached);
        scene.prepare(&d, &q, &table, &v_hotel);
        scene.resize_shadow(&d, low);
        scene.prepare(&d, &q, &table, &moving.view());
        check(&scene, low);
        scene.resize_shadow(&d, SHADOW_SIZE);
        check(&scene, SHADOW_SIZE);

        // Indoor room edits (placing furniture, restyling props) must never
        // rebuild the horizon or invalidate the cached valley shadow map.
        let mut room_edit = Game::new(1737324).unwrap();
        room_edit.start();
        let mut cached_hor = Horizon::new(SHADOW_SIZE);
        {
            let v0 = room_edit.view();
            cached_hor.prepare(&d, &q, &table, &v0);
            let sky0 = SkyFrame::new(&v0.environment.sky, &v0.environment.landscape, &cached_hor);
            assert!(cached_hor.sun_changed(sky0, v0.bend));
            assert!(!cached_hor.sun_changed(sky0, v0.bend));
        }
        room_edit.rule("create('table',0,0)", 0).unwrap();
        {
            let v1 = room_edit.view();
            assert!(
                cached_hor
                    .resolve(&d, &q, &table, LandscapeView::new(&v1))
                    .is_none()
            );
            let sky1 = SkyFrame::new(&v1.environment.sky, &v1.environment.landscape, &cached_hor);
            assert!(!cached_hor.sun_changed(sky1, v1.bend));
        }
        room_edit
            .rule("styleProp('piano',-3,-5,{color:0x2b4c6f})", 0)
            .unwrap();
        {
            let v2 = room_edit.view();
            assert!(
                cached_hor
                    .resolve(&d, &q, &table, LandscapeView::new(&v2))
                    .is_none()
            );
            let sky2 = SkyFrame::new(&v2.environment.sky, &v2.environment.landscape, &cached_hor);
            assert!(!cached_hor.sun_changed(sky2, v2.bend));
        }
    }

    #[test]
    fn parallel_bucket_sort_matches_sequential_order() {
        let make = |n: usize, style: f32| -> Vec<Instance> {
            (0..n)
                .map(|i| {
                    let x = ((i * 37) % 19) as f32 * 18. - 160.;
                    let z = ((i * 53) % 17) as f32 * 18. - 150.;
                    let spin = if i % 7 == 0 { 1. } else { 0. };
                    Instance {
                        transform: Mat4::from_translation(vec3(x, i as f32, z)),
                        tint: [1.; 4],
                        params: [0., 0., i as f32, style],
                        motion: [x, z, spin, 0.],
                    }
                })
                .collect()
        };
        let sequential = |opaque: &mut BTreeMap<Shape, Vec<Instance>>, moving: bool| {
            for (shape, set) in opaque {
                if matches!(
                    shape,
                    Shape::Block | Shape::Course(_) | Shape::Roof | Shape::Cylinder | Shape::Cone
                ) || set.first().is_some_and(visibility::vegetation)
                {
                    set.sort_by_key(|i| (visibility::animated(i), visibility::cell(i)));
                } else if moving {
                    set.sort_by_key(visibility::animated);
                }
            }
        };
        for (counts, moving) in [
            // Exercises parallel outer + par_sort_by_key inner (>= 2048) and moving non-spatial bucket.
            ((2400, 64, 32), true),
            // Exercises sequential threshold (< 1024) with static and moving scenes.
            ((64, 32, 16), true),
            ((64, 32, 16), false),
        ] {
            let mut got = BTreeMap::from([
                (Shape::Block, make(counts.0, 33.)),
                (Shape::Craft(0, false), make(counts.1, 37.)),
                (Shape::Cylinder, make(counts.2, 33.)),
            ]);
            let mut want = got.clone();
            sort_buckets(&mut got, moving);
            sequential(&mut want, moving);
            for (k, g) in &got {
                assert_eq!(
                    bytemuck::cast_slice::<_, u8>(g),
                    bytemuck::cast_slice::<_, u8>(&want[k]),
                    "mismatch for {k:?} (moving={moving})"
                );
            }
        }
    }
}
