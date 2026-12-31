//! Living town below the terrace: townspeople, vintage cars, cyclists,
//! riverboats with wakes, chimney smoke, wheeling spire birds and a distant
//! valley express train. Built once per landscape survey and animated wholly
//! on the GPU against `f.eye_time.w` and `f.bend`, costing zero CPU per frame.
use super::*;
use crate::geometry::{Instance, hash, rgb};
use dream_scenery::{
    Asset,
    vista::{Landscape, Piece, Site, Vista, WALK_LIMIT},
};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2, vec3};
use std::f32::consts::TAU;
use std::sync::OnceLock;

#[path = "townlife/meshes.rs"]
mod meshes;

const KIND_PERSON: f32 = 1.0;
const KIND_CAR: f32 = 2.0;
const KIND_CYCLIST: f32 = 3.0;
const KIND_BOAT: f32 = 4.0;
const KIND_BIRD: f32 = 5.0;
const KIND_TRAIN: f32 = 6.0;

const FX_SHADOW: f32 = 10.0;
const FX_CAR_LIGHTS: f32 = 11.0;
const FX_BOAT_WAKE: f32 = 12.0;
const FX_SMOKE: f32 = 13.0;

const ACT_WALK: f32 = 0.0;
const ACT_STAND: f32 = 1.0;
const ACT_LEAN: f32 = 2.0;
const ACT_SEATED: f32 = 3.0;

#[derive(Clone, Copy)]
struct PathSpan {
    start: u32,
    count: u32,
    ds: f32,
    length: f32,
}

struct GpuMesh {
    v: gpu::Buffer,
    i: gpu::Buffer,
    index_format: gpu::IndexFormat,
    n: u32,
}

impl GpuMesh {
    fn upload(d: &gpu::Device, label: &str, data: meshes::MeshData) -> Self {
        let n = data.indices.len() as u32;
        let compact = compact_indices(data.vertices.len(), &data.indices);
        let (elements, index_format) = match compact.as_deref() {
            Some(ids) => (cast_slice(ids), gpu::IndexFormat::Uint16),
            None => (cast_slice(&data.indices), gpu::IndexFormat::Uint32),
        };
        Self {
            v: init(d, label, Use::VERTEX, cast_slice(&data.vertices)),
            i: init(d, label, Use::INDEX, elements),
            index_format,
            n,
        }
    }

    fn bind(&self, r: &mut gpu::RenderPass) {
        r.set_vertex_buffer(0, self.v.slice(..));
        r.set_index_buffer(self.i.slice(..), self.index_format);
    }
}

struct SharedMeshes {
    person: GpuMesh,
    car: GpuMesh,
    cyclist: GpuMesh,
    boat: GpuMesh,
    bird: GpuMesh,
    train: GpuMesh,
    fx_quad: GpuMesh,
    wake: GpuMesh,
}

impl SharedMeshes {
    fn new(d: &gpu::Device) -> Self {
        Self {
            person: GpuMesh::upload(d, "Town person", meshes::person_mesh()),
            car: GpuMesh::upload(d, "Town car", meshes::car_mesh()),
            cyclist: GpuMesh::upload(d, "Town cyclist", meshes::cyclist_mesh()),
            boat: GpuMesh::upload(d, "Town boat", meshes::boat_mesh()),
            bird: GpuMesh::upload(d, "Town bird", meshes::bird_mesh()),
            train: GpuMesh::upload(d, "Town train", meshes::train_car_mesh()),
            fx_quad: GpuMesh::upload(d, "Town fx quad", meshes::fx_quad_mesh()),
            wake: GpuMesh::upload(d, "Town boat wake", meshes::wake_ribbon_mesh()),
        }
    }
}

struct Bucket {
    buf: gpu::Buffer,
    count: u32,
}

impl Bucket {
    fn upload(d: &gpu::Device, label: &str, rows: &[Instance]) -> Option<Self> {
        if rows.is_empty() {
            return None;
        }
        Some(Self {
            buf: init(d, label, Use::VERTEX, cast_slice(rows)),
            count: rows.len() as u32,
        })
    }
}

pub(super) struct ActiveLife {
    paths: gpu::Buffer,
    group: OnceLock<gpu::BindGroup>,
    people: Option<Bucket>,
    cars: Option<Bucket>,
    cyclists: Option<Bucket>,
    boats: Option<Bucket>,
    birds: Option<Bucket>,
    train: Option<Bucket>,
    fx_quads: Option<Bucket>,
    wakes: Option<Bucket>,
}

#[derive(Default)]
pub(in crate::render) struct TownLife {
    meshes: Option<SharedMeshes>,
    active: Option<ActiveLife>,
}

impl TownLife {
    pub(super) fn take_active(&mut self) -> Option<ActiveLife> {
        self.active.take()
    }

    pub(super) fn set_active(&mut self, active: Option<ActiveLife>) {
        self.active = active;
    }

    pub(super) fn prepare(
        &mut self,
        d: &gpu::Device,
        vista: &Vista,
        panorama_land: &Asset,
        scene: LandscapeView<'_>,
    ) {
        let plan = survey(vista, panorama_land, scene.recipe, scene.site, scene.seed);
        if plan.is_empty() {
            self.active = None;
            return;
        }
        self.meshes.get_or_insert_with(|| SharedMeshes::new(d));
        let path_data = if plan.paths.is_empty() {
            vec![[0.0_f32; 4]]
        } else {
            plan.paths
        };
        let paths = init(d, "Town life paths", Use::STORAGE, cast_slice(&path_data));
        self.active = Some(ActiveLife {
            paths,
            group: OnceLock::new(),
            people: Bucket::upload(d, "Town people", &plan.people),
            cars: Bucket::upload(d, "Town cars", &plan.cars),
            cyclists: Bucket::upload(d, "Town cyclists", &plan.cyclists),
            boats: Bucket::upload(d, "Town boats", &plan.boats),
            birds: Bucket::upload(d, "Town birds", &plan.birds),
            train: Bucket::upload(d, "Town train", &plan.train),
            fx_quads: Bucket::upload(d, "Town fx quads", &plan.fx_quads),
            wakes: Bucket::upload(d, "Town wakes", &plan.wakes),
        });
    }

    pub(in crate::render) fn draw_opaque(
        &self,
        d: &gpu::Device,
        r: &mut gpu::RenderPass,
        p: &Pipelines,
        valley: &gpu::BindGroup,
    ) {
        let (Some(meshes), Some(active)) = (&self.meshes, &self.active) else {
            return;
        };
        let path_group = active.group.get_or_init(|| {
            pipeline::group_from(d, &p.town_paths, &[active.paths.as_entire_binding()], 8)
        });
        let mut bound = false;
        let mut draw_bucket = |mesh: &GpuMesh, bucket: &Option<Bucket>| {
            let Some(b) = bucket else { return };
            if !bound {
                r.set_pipeline(&p.town_life);
                r.set_bind_group(0, valley, &[]);
                r.set_bind_group(1, path_group, &[]);
                bound = true;
            }
            mesh.bind(r);
            r.set_vertex_buffer(1, b.buf.slice(..));
            r.draw_indexed(0..mesh.n, 0, 0..b.count);
        };
        draw_bucket(&meshes.person, &active.people);
        draw_bucket(&meshes.car, &active.cars);
        draw_bucket(&meshes.cyclist, &active.cyclists);
        draw_bucket(&meshes.boat, &active.boats);
        draw_bucket(&meshes.bird, &active.birds);
        draw_bucket(&meshes.train, &active.train);
    }

    pub(in crate::render) fn draw_fx(
        &self,
        d: &gpu::Device,
        r: &mut gpu::RenderPass,
        p: &Pipelines,
        valley: &gpu::BindGroup,
    ) {
        let (Some(meshes), Some(active)) = (&self.meshes, &self.active) else {
            return;
        };
        let path_group = active.group.get_or_init(|| {
            pipeline::group_from(d, &p.town_paths, &[active.paths.as_entire_binding()], 8)
        });
        let mut bound = false;
        let mut draw_bucket = |mesh: &GpuMesh, bucket: &Option<Bucket>| {
            let Some(b) = bucket else { return };
            if !bound {
                r.set_pipeline(&p.town_life_fx);
                r.set_bind_group(0, valley, &[]);
                r.set_bind_group(1, path_group, &[]);
                bound = true;
            }
            mesh.bind(r);
            r.set_vertex_buffer(1, b.buf.slice(..));
            r.draw_indexed(0..mesh.n, 0, 0..b.count);
        };
        draw_bucket(&meshes.wake, &active.wakes);
        draw_bucket(&meshes.fx_quad, &active.fx_quads);
    }
}

#[derive(Default)]
struct Plan {
    paths: Vec<[f32; 4]>,
    people: Vec<Instance>,
    cars: Vec<Instance>,
    cyclists: Vec<Instance>,
    boats: Vec<Instance>,
    birds: Vec<Instance>,
    train: Vec<Instance>,
    fx_quads: Vec<Instance>,
    wakes: Vec<Instance>,
}

impl Plan {
    fn is_empty(&self) -> bool {
        self.people.is_empty()
            && self.cars.is_empty()
            && self.cyclists.is_empty()
            && self.boats.is_empty()
            && self.birds.is_empty()
            && self.train.is_empty()
            && self.fx_quads.is_empty()
            && self.wakes.is_empty()
    }

    fn push_path(&mut self, pts: &[Vec3], ds: f32) -> Option<PathSpan> {
        if pts.len() < 2 {
            return None;
        }
        // Cumulative arc length along the raw polyline
        let mut cum = Vec::with_capacity(pts.len());
        cum.push(0.0_f32);
        for w in pts.windows(2) {
            cum.push(*cum.last().unwrap() + w[0].distance(w[1]));
        }
        let total = *cum.last().unwrap();
        if total < ds * 2.0 {
            return None;
        }
        let steps = (total / ds).round().max(2.0) as usize;
        let actual_ds = total / steps as f32;
        let start = self.paths.len() as u32;
        let mut j = 0usize;
        for i in 0..=steps {
            let target = (i as f32 * actual_ds).min(total);
            while j + 2 < pts.len() && cum[j + 1] < target {
                j += 1;
            }
            let span = (cum[j + 1] - cum[j]).max(1e-5);
            let t = ((target - cum[j]) / span).clamp(0.0, 1.0);
            let p = pts[j].lerp(pts[j + 1], t);
            self.paths.push([p.x, p.y, p.z, 0.0]);
        }
        let count = (steps + 1) as u32;
        Some(PathSpan {
            start,
            count,
            ds: actual_ds,
            length: total,
        })
    }
}

fn inst(
    c0: [f32; 4],
    c1: [f32; 4],
    c2: [f32; 4],
    c3: [f32; 4],
    tint: [f32; 4],
    params: [f32; 4],
    motion: [f32; 4],
) -> Instance {
    Instance {
        transform: Mat4::from_cols_array_2d(&[c0, c1, c2, c3]),
        tint,
        params,
        motion,
    }
}

fn rnd(seed: u32, salt: u32) -> f32 {
    hash(seed.wrapping_mul(0x9e3779b1).wrapping_add(salt * 7919) as usize)
}

/// Smooth a polyline's lateral/XZ jitter while keeping exact endpoints and terrain heights.
fn smooth_points(pts: &mut [Vec3], passes: usize) {
    if pts.len() < 3 {
        return;
    }
    let mut tmp = pts.to_vec();
    for _ in 0..passes {
        for i in 1..pts.len() - 1 {
            tmp[i] = pts[i - 1] * 0.25 + pts[i] * 0.50 + pts[i + 1] * 0.25;
        }
        pts.copy_from_slice(&tmp);
    }
}

fn dry_floor(vista: &Vista, p: Vec2) -> Option<f32> {
    if p.length_squared() >= (WALK_LIMIT - 1.0).powi(2) {
        return None;
    }
    vista
        .ground(p, 0., false)
        .filter(|g| !g.water && g.bridge.is_none() && g.ceiling - g.floor > 2.2)
        .map(|g| g.floor)
}

fn clear_lane(vista: &Vista, p: Vec2, across: Vec2, half_w: f32) -> Option<f32> {
    let y0 = dry_floor(vista, p)?;
    for s in [-1.0_f32, 1.0] {
        let q = p + across * (s * half_w);
        let y = dry_floor(vista, q)?;
        if (y - y0).abs() > 0.24 {
            return None;
        }
    }
    Some(y0)
}

/// Trace smooth continuous polylines along the north quay at a preferred inland
/// bank distance (in metres from the water edge), nudging smoothly around lamps,
/// planters, benches and bridge approaches.
#[allow(clippy::too_many_arguments)]
fn trace_quay_segments(
    vista: &Vista,
    recipe: &Landscape,
    site: Site,
    seed: u32,
    prefer_bank: f32,
    offsets: &[f32],
    half_w: f32,
    min_len: f32,
) -> Vec<Vec<Vec3>> {
    let mut segments = Vec::new();
    let mut current: Vec<Vec3> = Vec::new();
    let mut prev_bank = prefer_bank;
    let step = 1.6_f32;
    let mut x = -82.0_f32;
    while x <= 82.0 {
        let (zr, wr) = recipe.river_at(seed, site, x);
        let (zr2, wr2) = recipe.river_at(seed, site, x + 0.5);
        let edge0 = vec2(x, zr - wr);
        let edge1 = vec2(x + 0.5, zr2 - wr2);
        let tangent = (edge1 - edge0).normalize_or_zero();
        let inland = vec2(tangent.y, -tangent.x); // roughly -Z (inland north)
        let mut chosen = None;
        for &off in offsets {
            let bank = prefer_bank + off;
            if !current.is_empty() && (bank - prev_bank).abs() > 0.95 {
                continue;
            }
            let p = edge0 + inland * bank;
            if recipe.fields.town_at(p, recipe.town) < 0.10 {
                continue;
            }
            if let Some(y) = clear_lane(vista, p, inland, half_w)
                && current
                    .last()
                    .is_none_or(|prev| (y - prev.y).abs() < 0.35)
            {
                chosen = Some((vec3(p.x, y, p.y), bank));
                break;
            }
        }
        if let Some((pt, bank)) = chosen {
            current.push(pt);
            prev_bank = bank;
        } else {
            if current.len() >= 4
                && current.first().unwrap().distance(*current.last().unwrap()) >= min_len
            {
                smooth_points(&mut current, 2);
                // Re-ground Y onto exact terrain after lateral smoothing.
                for p in &mut current {
                    if let Some(y) = dry_floor(vista, p.xz()) {
                        p.y = y;
                    }
                }
                segments.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
            prev_bank = prefer_bank;
        }
        x += step;
    }
    if current.len() >= 4 && current.first().unwrap().distance(*current.last().unwrap()) >= min_len {
        smooth_points(&mut current, 2);
        for p in &mut current {
            if let Some(y) = dry_floor(vista, p.xz()) {
                p.y = y;
            }
        }
        segments.push(current);
    }
    segments
}

/// Trace a walkable arched path directly over a bridge parcel using its real
/// deck heights and approach ramps.
fn trace_bridge_path(vista: &Vista, key: u32) -> Option<Vec<Vec3>> {
    let span = vista.span(key, 0.)?;
    let reach = span.length * 0.5 + 3.2;
    let steps = (2.0 * reach / 0.85).ceil().max(8.0) as usize;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let s = -reach + (2.0 * reach) * (i as f32 / steps as f32);
        let p = span.center + span.axis * s;
        let g = vista.ground(p, 0., false)?;
        if g.water || g.ceiling - g.floor < 2.1 {
            return None;
        }
        pts.push(vec3(p.x, g.floor, p.y));
    }
    Some(pts)
}

/// Height sampler over the full extended panorama mesh (out to ±650 m).
struct PanoramaGround<'a> {
    axis: Vec<f32>,
    verts: &'a [dream_scenery::Vertex],
}

impl<'a> PanoramaGround<'a> {
    fn new(asset: &'a Asset) -> Option<Self> {
        let part = asset.parts.first()?;
        let side = part.vertices.len().isqrt();
        if side < 4 || side * side != part.vertices.len() {
            return None;
        }
        Some(Self {
            axis: part.vertices[..side].iter().map(|v| v.position[0]).collect(),
            verts: &part.vertices,
        })
    }

    fn at(&self, p: Vec2) -> f32 {
        let n = self.axis.len();
        let slot = |x: f32| {
            let i = self.axis.partition_point(|&a| a <= x).clamp(1, n - 1) - 1;
            let span = (self.axis[i + 1] - self.axis[i]).max(1e-6);
            let t = (x - self.axis[i]) / span;
            (i, t.clamp(0.0, 1.0))
        };
        let ((i, x), (j, z)) = (slot(p.x), slot(p.y));
        let y = |di: usize, dj: usize| self.verts[(j + dj) * n + i + di].position[1];
        y(0, 0) * (1.0 - x.max(z))
            + y(1, 1) * x.min(z)
            + if x > z {
                y(1, 0) * (x - z)
            } else {
                y(0, 1) * (z - x)
            }
    }
}

fn coat_palette(u: f32) -> [f32; 4] {
    // Rich dark evening overcoats: charcoal, midnight navy, burgundy, espresso, dark loden, slate.
    const COATS: [u32; 8] = [
        0x1d2028, 0x202736, 0x3b1f26, 0x29231f, 0x232d28, 0x2b2c34, 0x362a24, 0x1a1e24,
    ];
    rgb(COATS[(u * COATS.len() as f32).min(7.0) as usize])
}

fn accent_palette(u: f32) -> [f32; 4] {
    // Scarves & rain umbrellas: deep wine, dark navy, forest green, warm camel, charcoal, plum.
    const ACCENTS: [u32; 6] = [0x6e242c, 0x21354a, 0x234236, 0x8a6444, 0x24252c, 0x4b263d];
    rgb(ACCENTS[(u * ACCENTS.len() as f32).min(5.0) as usize])
}

fn car_palette(u: f32) -> [f32; 4] {
    // Classic 1950s European night paints: midnight blue, oxblood, racing green, anthracite, cream, pewter.
    const PAINTS: [u32; 6] = [0x1b2d45, 0x5c1d28, 0x1c3a32, 0x2a2c34, 0xcabca4, 0x4d5662];
    rgb(PAINTS[(u * PAINTS.len() as f32).min(5.0) as usize])
}

fn survey(
    vista: &Vista,
    panorama_land: &Asset,
    recipe: &Landscape,
    site: Site,
    raw_seed: u32,
) -> Plan {
    let mut plan = Plan::default();
    let seed = recipe.seed.unwrap_or(raw_seed);
    let sea = vista
        .water
        .parts
        .first()
        .and_then(|p| p.vertices.first())
        .map(|v| v.position[1]);
    let has_town = recipe.town >= 0.12 || !recipe.fields.town.is_empty();

    // 1. Spire birds (always wheel over the town spire or highest landmark).
    if has_town {
        populate_birds(vista, seed, &mut plan);
    }

    // 2. Riverboats + Kelvin wakes + lantern reflections along the river channel.
    if let Some(water_y) = sea
        && recipe.river >= 4.2
        && has_town
    {
        populate_boats(vista, recipe, site, seed, water_y, &mut plan);
    }

    if !has_town {
        return plan;
    }

    // 3. Vintage cars & cyclists along the quay carriageway and inner avenues.
    populate_traffic(vista, recipe, site, seed, &mut plan);

    // 4. Townspeople: solo walkers, couples, groups, umbrella carriers, bridge
    //    crossers, river-wall leaners, and cafe patrons.
    populate_people(vista, recipe, site, seed, &mut plan);

    // 5. Wind-bent chimney smoke rising from actual rooftop brick chimney stacks.
    populate_smoke(vista, seed, &mut plan);

    // 6. Distant valley night express train gliding across the dark foothills.
    if recipe.relief >= 0.15 {
        populate_train(panorama_land, recipe, site, seed, sea.unwrap_or(-site.drop), &mut plan);
    }

    plan
}

#[allow(clippy::too_many_arguments)]
fn add_shadow(
    plan: &mut Plan,
    c0: [f32; 4],
    c1: [f32; 4],
    half_w: f32,
    half_l: f32,
    darkness: f32,
    ping_pong: f32,
    c3: [f32; 4],
    seed: f32,
) {
    plan.fx_quads.push(inst(
        c0,
        c1,
        [half_w, half_l, darkness, ping_pong],
        c3,
        [0.02, 0.02, 0.03, darkness],
        [0.0; 4],
        [FX_SHADOW, 0.0, seed, 0.0],
    ));
}

fn populate_traffic(
    vista: &Vista,
    recipe: &Landscape,
    site: Site,
    seed: u32,
    plan: &mut Plan,
) {
    // Primary quay carriageway: runs smoothly along bank ≈ 3.15..4.15 m between
    // the riverside planters/benches and the shopfront sidewalk.
    let road_segs = trace_quay_segments(
        vista,
        recipe,
        site,
        seed,
        3.25,
        &[0.0, 0.25, -0.20, 0.50, -0.40, 0.75, 1.0],
        0.74,
        24.0,
    );

    let mut car_id = 0u32;
    let mut bike_id = 0u32;
    for (seg_idx, pts) in road_segs.iter().enumerate() {
        let Some(span) = plan.push_path(pts, 1.5) else {
            continue;
        };
        // One-way flow along the narrow historic quay carriageway prevents head-on overlap.
        let dir = if seg_idx % 2 == 0 { 1.0_f32 } else { -1.0 };
        let n_cars = ((span.length / 32.0).round() as usize).clamp(1, 5);
        let spacing = span.length / n_cars as f32;
        for i in 0..n_cars {
            let k = 10_000 + car_id * 37;
            // Stagger car phases so at t = 2.0 at least 1-2 cars are cleanly visible in 09 & 10.
            let s0 = (i as f32 + 0.18 + 0.36 * rnd(seed, k)) * spacing;
            let speed = dir * (4.8 + 1.4 * rnd(seed, k + 1));
            let color = car_palette(rnd(seed, k + 2));
            let scale = 0.96 + 0.08 * rnd(seed, k + 3);
            let c0 = [span.start as f32, span.count as f32, span.ds, speed];
            let c1 = [s0, 0.0, 0.0, scale];
            let c2 = [0.30, 0.78 * scale, 2.02 * scale, 0.0];
            plan.cars.push(inst(
                c0,
                c1,
                c2,
                [0.0; 4],
                color,
                [1.0, 0.84, 0.56, 1.0],
                [KIND_CAR, 0.0, rnd(seed, k + 4), 1.0],
            ));
            // Underbody contact shadow
            add_shadow(
                plan,
                c0,
                c1,
                0.96 * scale,
                2.28 * scale,
                0.78,
                0.0,
                [0.0; 4],
                rnd(seed, k + 5),
            );
            // Wet-road headlight cones & ruby-red taillight reflection streaks
            plan.fx_quads.push(inst(
                c0,
                c1,
                [0.0, 0.78 * scale, 2.02 * scale, 1.0],
                [0.0; 4],
                [1.0, 0.80, 0.48, 1.0],
                [1.0, 0.14, 0.10, 1.0],
                [FX_CAR_LIGHTS, 0.0, rnd(seed, k + 6), 1.0],
            ));
            car_id += 1;
        }

        // Vintage cyclists gliding smoothly along the inner edge of the quay road.
        let n_bikes = ((span.length / 28.0).round() as usize).clamp(1, 5);
        let b_space = span.length / n_bikes as f32;
        for i in 0..n_bikes {
            let k = 20_000 + bike_id * 41;
            let b_dir = if i % 2 == 0 { dir } else { -dir };
            let s0 = (i as f32 + 0.52 + 0.25 * rnd(seed, k)) * b_space;
            let speed = b_dir * (3.1 + 0.9 * rnd(seed, k + 1));
            let lat = if b_dir * dir > 0.0 { 0.56 } else { -0.56 };
            let c0 = [span.start as f32, span.count as f32, span.ds, speed];
            let c1 = [s0, lat, 0.0, 0.96 + 0.08 * rnd(seed, k + 2)];
            let c2 = [0.33, 0.24, 0.86, 0.0];
            plan.cyclists.push(inst(
                c0,
                c1,
                c2,
                [0.0; 4],
                coat_palette(rnd(seed, k + 3)),
                accent_palette(rnd(seed, k + 4)),
                [KIND_CYCLIST, 0.0, rnd(seed, k + 5), 1.0],
            ));
            add_shadow(
                plan,
                c0,
                c1,
                0.36,
                0.96,
                0.62,
                0.0,
                [0.0; 4],
                rnd(seed, k + 6),
            );
            // Cyclist dynamo lamp pool & tiny red tail glint on wet cobbles
            plan.fx_quads.push(inst(
                c0,
                c1,
                [1.0, 0.26, 0.86, 0.58],
                [0.0; 4],
                [1.0, 0.82, 0.50, 1.0],
                [1.0, 0.14, 0.10, 1.0],
                [FX_CAR_LIGHTS, 1.0, rnd(seed, k + 7), 1.0],
            ));
            bike_id += 1;
        }
    }

    // Secondary inner town avenue behind the waterfront row (adds traffic depth
    // glimpsed down cross-streets and from higher vantage points).
    let inner_segs = trace_quay_segments(
        vista,
        recipe,
        site,
        seed,
        14.6,
        &[0.0, 0.6, -0.6, 1.2, -1.2, 1.8, -1.8],
        0.78,
        20.0,
    );
    for pts in inner_segs.iter().take(2) {
        let Some(span) = plan.push_path(pts, 1.8) else {
            continue;
        };
        let n = ((span.length / 36.0).round() as usize).clamp(1, 2);
        for i in 0..n {
            let k = 15_000 + car_id * 37;
            let s0 = (i as f32 + 0.3 + 0.4 * rnd(seed, k)) * (span.length / n as f32);
            let speed = -(4.4 + 1.2 * rnd(seed, k + 1));
            let c0 = [span.start as f32, span.count as f32, span.ds, speed];
            let c1 = [s0, 0.0, 0.0, 1.0];
            plan.cars.push(inst(
                c0,
                c1,
                [0.30, 0.78, 2.02, 0.0],
                [0.0; 4],
                car_palette(rnd(seed, k + 2)),
                [1.0, 0.84, 0.56, 1.0],
                [KIND_CAR, 0.0, rnd(seed, k + 3), 1.0],
            ));
            plan.fx_quads.push(inst(
                c0,
                c1,
                [0.0, 0.78, 2.02, 0.95],
                [0.0; 4],
                [1.0, 0.80, 0.48, 1.0],
                [1.0, 0.14, 0.10, 1.0],
                [FX_CAR_LIGHTS, 0.0, rnd(seed, k + 4), 1.0],
            ));
            car_id += 1;
        }
    }
}

fn populate_people(
    vista: &Vista,
    recipe: &Landscape,
    site: Site,
    seed: u32,
    plan: &mut Plan,
) {
    let mut pid = 0u32;
    let spawn_walker = |plan: &mut Plan,
                            span: PathSpan,
                            s0: f32,
                            lat: f32,
                            speed: f32,
                            ping_pong: bool,
                            umbrella: bool,
                            k: u32| {
        let scale = 0.94 + 0.12 * rnd(seed, k);
        let walk_freq = 1.65 + 0.30 * rnd(seed, k + 1);
        let phase = rnd(seed, k + 2) * TAU;
        let pp = if ping_pong { 1.0 } else { 0.0 };
        let c0 = [span.start as f32, span.count as f32, span.ds, speed];
        let c1 = [s0, lat, 0.0, scale];
        let c2 = [if umbrella { 1.0 } else { 0.0 }, walk_freq, phase, pp];
        plan.people.push(inst(
            c0,
            c1,
            c2,
            [0.0; 4],
            coat_palette(rnd(seed, k + 3)),
            accent_palette(rnd(seed, k + 4)),
            [KIND_PERSON, ACT_WALK, rnd(seed, k + 5), 1.0],
        ));
        add_shadow(
            plan,
            c0,
            c1,
            0.34 * scale,
            0.36 * scale,
            0.58,
            pp,
            [0.0; 4],
            rnd(seed, k + 6),
        );
    };

    // 4a. Shopfront sidewalk (bank ≈ 4.35 m) & riverside towpath (bank ≈ 2.25 m).
    for (lane_idx, (prefer, offs, density)) in [
        (4.35_f32, &[0.0, -0.25, 0.25, -0.50, 0.50, -0.75][..], 14usize),
        (2.35_f32, &[0.0, 0.25, -0.25, 0.45, -0.45][..], 12usize),
    ]
    .into_iter()
    .enumerate()
    {
        let segs = trace_quay_segments(vista, recipe, site, seed, prefer, offs, 0.36, 12.0);
        let total_len: f32 = segs
            .iter()
            .map(|p| p.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>())
            .sum();
        if total_len < 8.0 {
            continue;
        }
        for pts in &segs {
            let Some(span) = plan.push_path(pts, 1.35) else {
                continue;
            };
            let share = ((span.length / total_len) * density as f32).round().max(1.0) as usize;
            let mut g_idx = 0usize;
            while g_idx < share {
                let k = 30_000 + pid * 43 + lane_idx as u32 * 500;
                let s0 = ((g_idx as f32 + 0.15 + 0.7 * rnd(seed, k)) / share as f32) * span.length;
                let dir = if rnd(seed, k + 7) > 0.48 { 1.0 } else { -1.0 };
                let speed = dir * (0.98 + 0.42 * rnd(seed, k + 8));
                let ping_pong = span.length < 48.0 || rnd(seed, k + 9) < 0.35;
                let r_group = rnd(seed, k + 10);
                if r_group < 0.42 && g_idx + 1 < share {
                    // Couple walking side by side
                    let umb_a = rnd(seed, k + 11) < 0.38;
                    let umb_b = !umb_a && rnd(seed, k + 12) < 0.12;
                    let pad = 0.2_f32.min(span.length * 0.5);
                    spawn_walker(plan, span, s0, -0.32, speed, ping_pong, umb_a, k);
                    spawn_walker(
                        plan,
                        span,
                        (s0 + 0.14).clamp(pad, span.length - pad),
                        0.32,
                        speed,
                        ping_pong,
                        umb_b,
                        k + 19,
                    );
                    pid += 2;
                    g_idx += 2;
                } else if r_group < 0.56 && g_idx + 2 < share {
                    // Small lively group of 3 strolling together
                    let umb = rnd(seed, k + 11) < 0.40;
                    let pad = 0.2_f32.min(span.length * 0.5);
                    spawn_walker(plan, span, s0, -0.34, speed, ping_pong, umb, k);
                    spawn_walker(
                        plan,
                        span,
                        (s0 + 0.22).clamp(pad, span.length - pad),
                        0.30,
                        speed,
                        ping_pong,
                        false,
                        k + 19,
                    );
                    spawn_walker(
                        plan,
                        span,
                        (s0 - 0.65).clamp(pad, span.length - pad),
                        0.06,
                        speed,
                        ping_pong,
                        rnd(seed, k + 13) < 0.25,
                        k + 31,
                    );
                    pid += 3;
                    g_idx += 3;
                } else {
                    // Solo walker
                    let umb = rnd(seed, k + 11) < 0.30;
                    let lat = (rnd(seed, k + 14) - 0.5) * 0.34;
                    spawn_walker(plan, span, s0, lat, speed, ping_pong, umb, k);
                    pid += 1;
                    g_idx += 1;
                }
            }
        }
    }

    // 4b. Bridge walkers crossing the arched stone/garden bridges (front and center in 09-city!).
    for lot in vista.parcels.iter().filter(|p| p.kind == "bridge") {
        let Some(pts) = trace_bridge_path(vista, lot.key) else {
            continue;
        };
        let Some(span) = plan.push_path(&pts, 0.9) else {
            continue;
        };
        let k = 45_000 + lot.key * 71;
        // One couple with umbrella + one solo walker strolling across each bridge.
        let s_pair = (0.34 + 0.26 * rnd(seed, k)) * span.length;
        let speed = if rnd(seed, k + 1) > 0.5 { 1.08 } else { -1.08 };
        let pad = 0.2_f32.min(span.length * 0.5);
        spawn_walker(plan, span, s_pair, -0.34, speed, true, true, k + 2);
        spawn_walker(
            plan,
            span,
            (s_pair + 0.16).clamp(pad, span.length - pad),
            0.34,
            speed,
            true,
            false,
            k + 17,
        );
        let s_solo = (0.68 + 0.18 * rnd(seed, k + 25)) * span.length;
        spawn_walker(
            plan,
            span,
            s_solo,
            0.55,
            -speed * 0.92,
            true,
            rnd(seed, k + 26) < 0.3,
            k + 29,
        );
        pid += 3;
    }

    // 4c. Static figures: leaning on the river parapet wall looking over the water!
    let mut placed_static: Vec<Vec2> = Vec::new();
    let spawn_static = |plan: &mut Plan,
                            pos: Vec3,
                            yaw: f32,
                            activity: f32,
                            umbrella: bool,
                            k: u32| {
        let scale = 0.95 + 0.10 * rnd(seed, k);
        let phase = rnd(seed, k + 1) * TAU;
        let c0 = [0.0; 4]; // path_count == 0 -> static pose at c3
        let c1 = [0.0, 0.0, 0.0, scale];
        let c2 = [if umbrella { 1.0 } else { 0.0 }, 0.85, phase, 0.0];
        let c3 = [pos.x, pos.y, pos.z, yaw];
        plan.people.push(inst(
            c0,
            c1,
            c2,
            c3,
            coat_palette(rnd(seed, k + 2)),
            accent_palette(rnd(seed, k + 3)),
            [KIND_PERSON, activity, rnd(seed, k + 4), 1.0],
        ));
        add_shadow(
            plan,
            c0,
            c1,
            0.35 * scale,
            0.35 * scale,
            0.60,
            0.0,
            c3,
            rnd(seed, k + 5),
        );
    };

    for slot in -10i32..=10 {
        let k = 55_000 + (slot + 16) as u32 * 53;
        if rnd(seed, k) > 0.42 {
            continue;
        }
        let x = slot as f32 * 5.8 + (rnd(seed, k + 1) - 0.5) * 2.2;
        let (zr, wr) = recipe.river_at(seed, site, x);
        let (zr2, wr2) = recipe.river_at(seed, site, x + 0.5);
        let tangent = vec2(0.5, (zr2 - wr2) - (zr - wr)).normalize_or_zero();
        let inland = vec2(tangent.y, -tangent.x);
        let p = vec2(x, zr - wr) + inland * 1.48;
        if recipe.fields.town_at(p, recipe.town) < 0.15 {
            continue;
        }
        let Some(y) = dry_floor(vista, p) else {
            continue;
        };
        if placed_static.iter().any(|q| q.distance(p) < 3.6) {
            continue;
        }
        // Face out over the river (-inland ≈ +Z).
        let out = -inland;
        let yaw = out.x.atan2(out.y);
        let pair = rnd(seed, k + 6) < 0.48;
        spawn_static(plan, vec3(p.x, y, p.y), yaw + 0.12, ACT_LEAN, false, k + 7);
        placed_static.push(p);
        pid += 1;
        if pair {
            let p2 = p + tangent * 0.72;
            if let Some(y2) = dry_floor(vista, p2) {
                spawn_static(
                    plan,
                    vec3(p2.x, y2, p2.y),
                    yaw - 0.16,
                    ACT_LEAN,
                    false,
                    k + 19,
                );
                placed_static.push(p2);
                pid += 1;
            }
        }
    }

    // 4d. Cafe patrons: discover actual marble cafe tables (`Piece::Post`, color `0xb8b4ac`)
    //     and seat/stand patrons right beside them under the striped cafe awnings!
    let mut cafe_tables: Vec<Vec3> = vista
        .instances
        .iter()
        .filter(|i| {
            i.piece == Piece::Post
                && i.color == 0xb8b4ac
                && (i.transform.x_axis.length() - 0.62).abs() < 0.08
                && i.transform.w_axis.z < -20.0
        })
        .map(|i| i.transform.w_axis.truncate())
        .collect();
    cafe_tables.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.z.total_cmp(&b.z)));

    let mut cafe_placed = 0usize;
    for (idx, &table) in cafe_tables.iter().enumerate() {
        let k = 65_000 + idx as u32 * 47;
        if rnd(seed, k) > 0.72 || cafe_placed >= 14 {
            continue;
        }
        let ground_y = table.y - 0.72;
        // Seat 1 or 2 people on the cafe chairs placed at dx = ±0.56 m in house.rs!
        let two = rnd(seed, k + 1) < 0.62;
        let sides: &[f32] = if two { &[-1.0, 1.0] } else { &[if rnd(seed, k + 2) > 0.5 { 1.0 } else { -1.0 }] };
        for &s in sides {
            let seat_p = vec3(table.x + s * 0.58, ground_y, table.z + 0.04 * s);
            // Face the table center
            let yaw = (-s * std::f32::consts::FRAC_PI_2) + (rnd(seed, k + 8) - 0.5) * 0.25;
            let standing_guest = !two && rnd(seed, k + 9) < 0.35;
            let act = if standing_guest { ACT_STAND } else { ACT_SEATED };
            let pos = if standing_guest {
                vec3(table.x + s * 0.82, ground_y, table.z + 0.35)
            } else {
                seat_p
            };
            spawn_static(plan, pos, yaw, act, false, k + if s > 0. { 13 } else { 23 });
            cafe_placed += 1;
            pid += 1;
        }
    }

    // 4e. Small standing/conversing pairs outside glowing shopfronts & near benches
    for slot in -8i32..=8 {
        let k = 75_000 + (slot + 12) as u32 * 61;
        if rnd(seed, k) > 0.34 {
            continue;
        }
        let x = slot as f32 * 7.4 + (rnd(seed, k + 1) - 0.5) * 2.5;
        let (zr, wr) = recipe.river_at(seed, site, x);
        let p = vec2(x, zr - wr - 4.45);
        if recipe.fields.town_at(p, recipe.town) < 0.20
            || placed_static.iter().any(|q| q.distance(p) < 4.5)
            || cafe_tables.iter().any(|t| t.xz().distance(p) < 2.2)
        {
            continue;
        }
        let Some(y) = dry_floor(vista, p) else {
            continue;
        };
        let p2 = p + vec2(0.76, 0.16);
        let Some(y2) = dry_floor(vista, p2) else {
            continue;
        };
        let a = (p2 - p).x.atan2((p2 - p).y);
        spawn_static(
            plan,
            vec3(p.x, y, p.y),
            a + 0.2,
            ACT_STAND,
            rnd(seed, k + 2) < 0.28,
            k + 3,
        );
        spawn_static(
            plan,
            vec3(p2.x, y2, p2.y),
            a + std::f32::consts::PI - 0.2,
            ACT_STAND,
            false,
            k + 17,
        );
        placed_static.push(p);
        pid += 2;
    }
    let _ = pid;
}

fn populate_boats(
    vista: &Vista,
    recipe: &Landscape,
    site: Site,
    seed: u32,
    sea: f32,
    plan: &mut Plan,
) {
    // Two opposing river lanes safely inside the navigable bridge arches.
    let boat_specs: &[(f32, f32, u32, f32)] = &[
        // (lane_offset_fraction, speed_mps, hull_color, start_fraction)
        (-0.20, 1.55, 0x3a2018, 0.42), // Closer to town quay, moving east (+X)
        (0.18, -1.32, 0x1c312c, 0.56), // Closer to hotel bank, moving west (-X)
    ];

    for (idx, &(frac, speed, hull_col, s_frac)) in boat_specs.iter().enumerate() {
        let mut best_pts: Vec<Vec3> = Vec::new();
        let mut pts = Vec::new();
        let mut x = -98.0_f32;
        while x <= 98.0 {
            let (zr, wr) = recipe.river_at(seed, site, x);
            let off = (wr * frac).clamp(-2.1, 2.1);
            let p = vec2(x, zr + off);
            if vista
                .terrain(p)
                .is_some_and(|(bed, _)| sea - bed > 0.42)
            {
                pts.push(vec3(p.x, sea, p.y));
            } else {
                if pts.len() > best_pts.len() {
                    best_pts = std::mem::take(&mut pts);
                } else {
                    pts.clear();
                }
            }
            x += 2.2;
        }
        if pts.len() > best_pts.len() {
            best_pts = pts;
        }
        if best_pts.len() < 12 {
            continue;
        }
        smooth_points(&mut best_pts, 2);
        for p in &mut best_pts {
            p.y = sea;
        }
        let Some(span) = plan.push_path(&best_pts, 2.0) else {
            continue;
        };
        let k = 85_000 + idx as u32 * 59;
        // Deterministic start position placed so the boat is alive in the central reach at t=2s.
        let s0 = (s_frac + (rnd(seed, k) - 0.5) * 0.08) * span.length;
        let c0 = [span.start as f32, span.count as f32, span.ds, speed];
        let c1 = [s0, 0.0, 0.0, 1.0];
        plan.boats.push(inst(
            c0,
            c1,
            [rnd(seed, k + 1) * TAU, 1.0, 3.6, 0.0],
            [0.0; 4],
            rgb(hull_col),
            rgb(recipe.lights),
            [KIND_BOAT, 0.0, rnd(seed, k + 2), 1.0],
        ));
        // Paired Kelvin V-wake + warm lantern water reflection ribbon
        plan.wakes.push(inst(
            c0,
            c1,
            [17.5, 4.6, 3.4, sea],
            [0.0; 4],
            rgb(recipe.lights),
            [1.0, 0.72, 0.36, 1.0],
            [FX_BOAT_WAKE, 0.0, rnd(seed, k + 3), 1.0],
        ));
    }
}

fn populate_smoke(vista: &Vista, seed: u32, plan: &mut Plan) {
    // Survey actual brick chimney stacks (`Piece::Cornice`, `course[0] == 8.0` = `cover::BRICK`).
    let mut stacks: Vec<Vec3> = vista
        .instances
        .iter()
        .filter(|i| {
            i.piece == Piece::Cornice
                && (i.course[0] - 8.0).abs() < 0.01
                && i.transform.w_axis.z < -22.0
                && i.transform.w_axis.x.abs() < 92.0
        })
        .map(|i| {
            let p = i.transform.w_axis.truncate();
            let half_h = i.transform.y_axis.length() * 0.5;
            // Pot top sits ~0.48 m above the brick shaft top.
            vec3(p.x, p.y + half_h + 0.48, p.z)
        })
        .collect();
    // Sort closest-to-camera-center first so foreground & midground roofs get priority.
    stacks.sort_by(|a, b| {
        let da = (a.x * 0.7).hypot(a.z + 55.0);
        let db = (b.x * 0.7).hypot(b.z + 55.0);
        da.total_cmp(&db)
    });

    let mut chosen: Vec<Vec3> = Vec::new();
    for (idx, &top) in stacks.iter().enumerate() {
        if chosen.len() >= 26 {
            break;
        }
        let k = 95_000 + idx as u32 * 31;
        if rnd(seed, k) > 0.68 {
            continue;
        }
        if chosen.iter().any(|c| c.xz().distance(top.xz()) < 6.2) {
            continue;
        }
        chosen.push(top);
    }

    // Gentle night valley breeze (blowing slightly eastward and southward toward the river).
    let wind_x = 0.72 + 0.25 * (rnd(seed, 99_001) - 0.5);
    let wind_z = 0.26 + 0.18 * (rnd(seed, 99_002) - 0.5);
    const PUFFS: usize = 12;
    for (ci, &top) in chosen.iter().enumerate() {
        let ck = 100_000 + ci as u32 * 97;
        let rise = 6.2 + 3.8 * rnd(seed, ck);
        let life = 9.0 + 4.5 * rnd(seed, ck + 1);
        let density = 0.16 + 0.10 * rnd(seed, ck + 2);
        for p in 0..PUFFS {
            let phase = (p as f32 + rnd(seed, ck + 10 + p as u32) * 0.65) / PUFFS as f32;
            plan.fx_quads.push(inst(
                [top.x, top.y, top.z, rise],
                [wind_x, wind_z, life, phase],
                [0.24, 1.55 + 0.55 * rnd(seed, ck + 3), density, p as f32],
                [0.0; 4],
                [0.72, 0.74, 0.80, density],
                [0.0; 4],
                [FX_SMOKE, 0.0, rnd(seed, ck + 30 + p as u32), 0.0],
            ));
        }
    }
}

fn populate_birds(vista: &Vista, seed: u32, plan: &mut Plan) {
    // Locate the actual copper church spire (`Piece::Spire`, `course[0] == 11.0`, height >= 7 m).
    let spire = vista
        .instances
        .iter()
        .filter(|i| {
            i.piece == Piece::Spire
                && (i.course[0] - 11.0).abs() < 0.01
                && i.transform.y_axis.length() >= 6.0
        })
        .max_by(|a, b| a.transform.y_axis.length().total_cmp(&b.transform.y_axis.length()))
        .map(|i| {
            let p = i.transform.w_axis.truncate();
            vec3(p.x, p.y + i.transform.y_axis.length() * 0.35, p.z)
        });
    let hub = spire.unwrap_or_else(|| {
        // Fallback: highest roof on the north town side.
        vista
            .instances
            .iter()
            .filter(|i| matches!(i.piece, Piece::Roof | Piece::Wall { .. }) && i.transform.w_axis.z < -25.0)
            .max_by(|a, b| a.transform.w_axis.y.total_cmp(&b.transform.w_axis.y))
            .map_or(vec3(18.0, 14.0, -64.0), |i| {
                i.transform.w_axis.truncate() + Vec3::Y * 8.0
            })
    });

    // 22 dark birds wheeling in banked orbits around the clock-tower spire,
    // plus 6 soaring wider across the town skyline.
    for i in 0..28u32 {
        let k = 120_000 + i * 37;
        let close = i < 22;
        let rx = if close {
            5.5 + 14.5 * rnd(seed, k)
        } else {
            24.0 + 18.0 * rnd(seed, k)
        };
        let rz = rx * (0.68 + 0.34 * rnd(seed, k + 1));
        let alt = if close {
            -4.5 + 12.5 * rnd(seed, k + 2)
        } else {
            -6.0 + 9.0 * rnd(seed, k + 2)
        };
        let dir = if i % 5 == 0 { -1.0 } else { 1.0 };
        let speed = dir * (0.24 + 0.24 * rnd(seed, k + 3));
        let phase = rnd(seed, k + 4) * TAU;
        let flap_freq = 4.6 + 2.2 * rnd(seed, k + 5);
        let flap_duty = 0.32 + 0.24 * rnd(seed, k + 6);
        let tilt = (rnd(seed, k + 7) - 0.5) * 0.28;
        let scale = 0.78 + 0.42 * rnd(seed, k + 8);
        let bob = 0.6 + 1.4 * rnd(seed, k + 9);
        let center = if close {
            hub
        } else {
            vec3(hub.x * 0.25, hub.y - 4.0, hub.z + 8.0)
        };
        plan.birds.push(inst(
            [center.x, center.y, center.z, rx],
            [rz, alt, speed, phase],
            [flap_freq, flap_duty, tilt, scale],
            [bob, 0.0, 0.0, 0.0],
            [0.05, 0.055, 0.075, 1.0],
            [0.0; 4],
            [KIND_BIRD, 0.0, rnd(seed, k + 10), 0.0],
        ));
    }
}

fn populate_train(
    panorama_land: &Asset,
    recipe: &Landscape,
    site: Site,
    seed: u32,
    sea: f32,
    plan: &mut Plan,
) {
    let Some(ground) = PanoramaGround::new(panorama_land) else {
        return;
    };
    // Trace a gentle hillside railway bench across the northern valley slopes
    // visible above the town rooflines in cameras 09 & 11 (z ≈ -175 .. -305).
    let mut best_pts: Vec<Vec3> = Vec::new();
    let mut best_score = 0.0_f32;
    for candidate in 0..5 {
        let target_h = sea + 20.0 + candidate as f32 * 4.5;
        let mut pts = Vec::new();
        let mut last_z = -225.0_f32;
        let mut x = -270.0_f32;
        while x <= 270.0 {
            // Find the z where terrain crosses target_h, staying near last_z for gentle curves.
            let mut best_z = None;
            let mut best_err = f32::INFINITY;
            let mut z = -155.0_f32;
            while z >= -340.0 {
                let y = ground.at(vec2(x, z));
                let err = (y - target_h).abs() + (z - last_z).abs() * 0.08;
                if err < best_err && (y - target_h).abs() < 8.5 {
                    best_err = err;
                    best_z = Some((z, y));
                }
                z -= 4.5;
            }
            if let Some((z_hit, y_hit)) = best_z {
                // Keep slightly proud of the hillside slope so coaches never bury in the mesh.
                let y_track = y_hit.max(target_h - 1.5) + 0.55;
                pts.push(vec3(x, y_track, z_hit));
                last_z = z_hit;
            }
            x += 8.0;
        }
        if pts.len() >= 24 {
            smooth_points(&mut pts, 4);
            // Re-seat Y above the smoothed terrain contour with a smooth low grade.
            for p in &mut pts {
                let gy = ground.at(p.xz());
                p.y = p.y.max(gy + 0.45);
            }
            smooth_points(&mut pts, 2);
            for p in &mut pts {
                let gy = ground.at(p.xz());
                p.y = p.y.max(gy + 0.35);
            }
            // Prefer contours clearly visible from the hotel terrace over the town roofs.
            let eye = vec3(site.center.x, 2.0, site.center.y - site.half.y);
            let mid = pts[pts.len() / 2];
            let elev = (mid.y - eye.y) / mid.xz().distance(eye.xz()).max(1.0);
            let score = pts.len() as f32 * if (0.02..0.18).contains(&elev) { 2.0 } else { 0.5 };
            if score > best_score {
                best_score = score;
                best_pts = pts;
            }
        }
    }
    if best_pts.len() < 20 {
        return;
    }
    let Some(span) = plan.push_path(&best_pts, 4.0) else {
        return;
    };

    // Scale softly with distance (matching outskirts.rs perspective cues) so the
    // string of warm glowing windows reads cleanly as a distant valley express.
    let scale = 0.68_f32;
    let car_gap = 14.9 * scale;
    let speed = 10.5_f32; // smooth distant glide
    // Position the consist in the central valley gap at t = 2.0 (deterministic per seed).
    let head_s0 = span.length * (0.46 + 0.06 * (rnd(seed, 140_001) - 0.5));
    let cars = 8usize;
    let lamp = rgb(recipe.lights);
    for i in 0..cars {
        let s0 = (head_s0 - i as f32 * car_gap).rem_euclid(span.length);
        let variant = if i == 0 {
            1.0 // locomotive
        } else if i + 1 == cars {
            2.0 // tail carriage with red markers
        } else {
            0.0 // lit passenger carriage
        };
        plan.train.push(inst(
            [span.start as f32, span.count as f32, span.ds, speed],
            [s0, 0.0, 0.0, scale],
            [variant, i as f32, 0.0, 0.0],
            [0.0; 4],
            [0.14, 0.16, 0.22, 1.0],
            lamp,
            [KIND_TRAIN, variant, rnd(seed, 140_010 + i as u32), 1.0],
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dream_scenery::vista::generate;

    fn hotel_vista(seed: u32, spec: &Landscape) -> (Site, Vista, Asset) {
        let site = Site::new(Vec2::ZERO, vec2(24., 17.), 11.85);
        let vista = generate(seed, site, spec).unwrap();
        let (land, _) = vista.panorama(seed, spec);
        (site, vista, land)
    }

    #[test]
    fn default_town_is_populated_deterministically_and_safely() {
        let spec = Landscape::default();
        for seed in [1737324, 613998] {
            let (site, vista, land) = hotel_vista(seed, &spec);
            let a = survey(&vista, &land, &spec, site, seed);
            let b = survey(&vista, &land, &spec, site, seed);
            assert_eq!(a.paths, b.paths);
            assert_eq!(a.people.len(), b.people.len());
            assert_eq!(a.cars.len(), b.cars.len());
            assert_eq!(a.cyclists.len(), b.cyclists.len());
            assert_eq!(a.boats.len(), b.boats.len());
            assert_eq!(a.birds.len(), b.birds.len());
            assert_eq!(a.train.len(), b.train.len());

            assert!(a.people.len() >= 25, "too few people: {}", a.people.len());
            assert!(!a.cars.is_empty(), "missing vintage cars");
            assert!(!a.cyclists.is_empty(), "missing cyclists");
            assert!(!a.boats.is_empty(), "missing riverboats");
            assert_eq!(a.boats.len(), a.wakes.len());
            assert!(a.birds.len() >= 20, "missing spire birds");
            assert!(a.train.len() >= 6, "missing distant valley train");
            assert!(
                a.fx_quads.iter().any(|q| q.motion[0] == FX_SMOKE),
                "missing chimney smoke"
            );
            assert!(
                a.fx_quads.iter().any(|q| q.motion[0] == FX_CAR_LIGHTS),
                "missing wet-road light streaks"
            );

            // Every path sample is finite.
            for p in &a.paths {
                assert!(p.iter().all(|v| v.is_finite()), "non-finite path point {p:?}");
            }
            // Every boat path sample stays inside deep river water.
            let sea = vista.water.parts[0].vertices[0].position[1];
            for boat in &a.boats {
                let start = boat.transform.x_axis.x as usize;
                let count = boat.transform.x_axis.y as usize;
                assert!(count >= 10);
                for pt in &a.paths[start..start + count] {
                    let (bed, _) = vista.terrain(vec2(pt[0], pt[2])).unwrap();
                    assert!(sea - bed > 0.35, "boat grounded at {pt:?} (depth {})", sea - bed);
                }
            }
        }
    }

    #[test]
    fn boat_mesh_clears_navigable_bridge_arch() {
        let boat = meshes::boat_mesh();
        let max_y = boat
            .vertices
            .iter()
            .map(|v| v.position[1])
            .fold(f32::NEG_INFINITY, f32::max);
        // settlement.rs bridge clearance is water + 1.78 m.
        assert!(max_y < 1.65, "boat too tall for bridges: {max_y}");
    }

    #[test]
    fn wild_landscape_spawns_no_town_traffic() {
        let spec = Landscape {
            town: 0.0,
            ..Default::default()
        };
        let (site, vista, land) = hotel_vista(1737324, &spec);
        let plan = survey(&vista, &land, &spec, site, 1737324);
        assert!(plan.is_empty());
    }

    #[test]
    fn duplicate_ground_axis_does_not_produce_nan() {
        let verts = [1.0, 2.0, 3.0, 4.0].map(|y| dream_scenery::Vertex {
            position: [0.0, y, 0.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
        });
        let g = PanoramaGround {
            axis: vec![0.0, 0.0],
            verts: &verts,
        };
        let h = g.at(Vec2::ZERO);
        assert!(h.is_finite(), "height should be finite, got {h}");
    }
}
