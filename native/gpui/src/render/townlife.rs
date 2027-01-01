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
use meshes::cars;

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
const FX_TRAIN_BEAM: f32 = 14.0;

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
    cars: [GpuMesh; cars::VARIANTS],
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
            cars: cars::car_meshes().map(|m| GpuMesh::upload(d, "Town car", m)),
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
    bounds: venue::Bounds,
}

impl Bucket {
    fn upload(
        d: &gpu::Device,
        label: &str,
        rows: &[Instance],
        bounds: venue::Bounds,
    ) -> Option<Self> {
        if rows.is_empty() {
            return None;
        }
        Some(Self {
            buf: init(d, label, Use::VERTEX, cast_slice(rows)),
            count: rows.len() as u32,
            bounds,
        })
    }
}

fn bucket_bounds(rows: &[Instance], paths: &[[f32; 4]], pad: Vec3) -> venue::Bounds {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    let mut grow = |p: Vec3| {
        lo = lo.min(p);
        hi = hi.max(p);
    };
    for row in rows {
        let kind = row.motion[0];
        if (kind - KIND_BIRD).abs() < 0.5 {
            let hub = row.transform.x_axis.truncate();
            let rx = row.transform.x_axis.w;
            let rz = row.transform.y_axis.x;
            let alt = row.transform.y_axis.y;
            let bob = row.transform.w_axis.x + rx * row.transform.z_axis.z.abs() + 2.0;
            grow(hub + vec3(-rx, alt - bob, -rz));
            grow(hub + vec3(rx, alt + bob, rz));
        } else if (kind - FX_SMOKE).abs() < 0.5 {
            let pot = row.transform.x_axis.truncate();
            let rise = row.transform.x_axis.w;
            let wind = vec2(row.transform.y_axis.x, row.transform.y_axis.y);
            let life = row.transform.y_axis.z;
            let r1 = row.transform.z_axis.y + 1.0;
            let tip = pot + vec3(wind.x * life, rise, wind.y * life);
            grow(pot.min(tip) - Vec3::splat(r1));
            grow(pot.max(tip) + Vec3::splat(r1));
        } else {
            let count = row.transform.x_axis.y.round() as usize;
            if count >= 2 {
                let start = row.transform.x_axis.x.round() as usize;
                let end = (start + count).min(paths.len());
                for pt in &paths[start..end] {
                    grow(vec3(pt[0], pt[1], pt[2]));
                }
            } else {
                grow(row.transform.w_axis.truncate());
            }
        }
    }
    if !lo.is_finite() {
        return venue::Bounds::new(Vec3::ZERO, Vec3::ZERO);
    }
    venue::Bounds::new(lo - pad, hi + pad)
}

pub(super) struct ActiveLife {
    paths: gpu::Buffer,
    group: OnceLock<gpu::BindGroup>,
    people: Option<Bucket>,
    cars: [Option<Bucket>; cars::VARIANTS],
    cyclists: Option<Bucket>,
    boats: Option<Bucket>,
    birds: Option<Bucket>,
    train: Option<Bucket>,
    fx_quads: Option<Bucket>,
    glow_quads: Option<Bucket>,
    train_beam: Option<Bucket>,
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
            people: Bucket::upload(
                d,
                "Town people",
                &plan.people,
                bucket_bounds(&plan.people, &path_data, vec3(1.5, 2.5, 1.5)),
            ),
            cars: std::array::from_fn(|body| {
                let rows: Vec<_> = plan
                    .cars
                    .iter()
                    .filter(|car| car.motion[1] as usize == body)
                    .copied()
                    .collect();
                let bounds = bucket_bounds(&rows, &path_data, vec3(3.0, 2.0, 3.0));
                Bucket::upload(d, "Town cars", &rows, bounds)
            }),
            cyclists: Bucket::upload(
                d,
                "Town cyclists",
                &plan.cyclists,
                bucket_bounds(&plan.cyclists, &path_data, vec3(1.5, 2.0, 1.5)),
            ),
            boats: Bucket::upload(
                d,
                "Town boats",
                &plan.boats,
                bucket_bounds(&plan.boats, &path_data, vec3(4.5, 2.5, 4.5)),
            ),
            birds: Bucket::upload(
                d,
                "Town birds",
                &plan.birds,
                bucket_bounds(&plan.birds, &path_data, vec3(2.0, 2.0, 2.0)),
            ),
            train: Bucket::upload(
                d,
                "Town train",
                &plan.train,
                bucket_bounds(&plan.train, &path_data, vec3(10.0, 5.0, 10.0)),
            ),
            fx_quads: Bucket::upload(
                d,
                "Town fx quads",
                &plan.fx_quads,
                bucket_bounds(&plan.fx_quads, &path_data, vec3(3.0, 2.5, 3.0)),
            ),
            glow_quads: Bucket::upload(
                d,
                "Town glow quads",
                &plan.glow_quads,
                bucket_bounds(&plan.glow_quads, &path_data, vec3(15.0, 1.5, 15.0)),
            ),
            train_beam: Bucket::upload(
                d,
                "Town train beam",
                &plan.train_beam,
                bucket_bounds(&plan.train_beam, &path_data, vec3(12.0, 5.0, 12.0)),
            ),
            wakes: Bucket::upload(
                d,
                "Town wakes",
                &plan.wakes,
                bucket_bounds(&plan.wakes, &path_data, vec3(15.0, 1.0, 15.0)),
            ),
        });
    }

    pub(in crate::render) fn draw_opaque(
        &self,
        d: &gpu::Device,
        r: &mut gpu::RenderPass,
        view: &venue::Frustum,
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
            if !view.sees(b.bounds) {
                return;
            }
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
        for (mesh, cars) in meshes.cars.iter().zip(&active.cars) {
            draw_bucket(mesh, cars);
        }
        draw_bucket(&meshes.cyclist, &active.cyclists);
        draw_bucket(&meshes.boat, &active.boats);
        draw_bucket(&meshes.bird, &active.birds);
        draw_bucket(&meshes.train, &active.train);
    }

    pub(in crate::render) fn draw_fx(
        &self,
        d: &gpu::Device,
        r: &mut gpu::RenderPass,
        view: &venue::Frustum,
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
            if !view.sees(b.bounds) {
                return;
            }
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
        let mut draw_glow = |bucket: &Option<Bucket>| {
            let Some(b) = bucket else { return };
            if !view.sees(b.bounds) {
                return;
            }
            r.set_pipeline(&p.town_life_glow);
            r.set_bind_group(0, valley, &[]);
            r.set_bind_group(1, path_group, &[]);
            meshes.fx_quad.bind(r);
            r.set_vertex_buffer(1, b.buf.slice(..));
            r.draw_indexed(0..meshes.fx_quad.n, 0, 0..b.count);
        };
        draw_glow(&active.glow_quads);
        draw_glow(&active.train_beam);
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
    glow_quads: Vec<Instance>,
    train_beam: Vec<Instance>,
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
            && self.glow_quads.is_empty()
            && self.train_beam.is_empty()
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

fn collect_quay_obstacles(vista: &Vista, sea: f32) -> Vec<(Vec2, f32)> {
    let mut out = Vec::new();
    for i in &vista.instances {
        let p = i.transform.w_axis.truncate();
        if p.z > -20.0 || p.z < -95.0 || p.x.abs() > 95.0 || p.y > sea + 5.5 {
            continue;
        }
        let rad = match i.piece {
            // Quay pine/broadleaf planters are 1.48 x 1.48 m boxes (half-width 0.74 m) around the trunk.
            Piece::Pine(_) | Piece::Broadleaf(_) => 0.84,
            // Quay benches (0x452e2b seat bearer, 0.60 m deep across quay).
            Piece::Cornice if i.color == 0x452e2b => 0.52,
            // Street lamp posts and marble cafe tables (building walls/steps are already tested by vista.ground).
            Piece::Post => {
                let r = i.transform.x_axis.length().max(i.transform.z_axis.length()) * 0.5;
                if r > 0.25 { 0.42 } else { 0.22 }
            }
            _ => continue,
        };
        out.push((p.xz(), rad));
    }
    out
}

fn clear_lane(
    vista: &Vista,
    obstacles: &[(Vec2, f32)],
    p: Vec2,
    across: Vec2,
    half_w: f32,
) -> Option<f32> {
    let y0 = dry_floor(vista, p)?;
    for frac in [-1.0_f32, -0.5, 0.5, 1.0] {
        let q = p + across * (frac * half_w);
        let y = dry_floor(vista, q)?;
        if (y - y0).abs() > 0.24 {
            return None;
        }
    }
    for &(obs, rad) in obstacles {
        if obs.distance(p) < half_w + rad {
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
    obstacles: &[(Vec2, f32)],
    recipe: &Landscape,
    site: Site,
    seed: u32,
    prefer_bank: f32,
    offsets: &[f32],
    half_w: f32,
    min_len: f32,
) -> Vec<Vec<Vec3>> {
    let finalize = |raw: &[Vec3]| -> Vec<Vec3> {
        let mut smoothed = raw.to_vec();
        smooth_points(&mut smoothed, 2);
        for (idx, p) in smoothed.iter_mut().enumerate() {
            let safe = obstacles
                .iter()
                .all(|&(obs, rad)| obs.distance(p.xz()) >= half_w + rad - 0.08);
            if !safe {
                *p = raw[idx];
            } else if let Some(y) = dry_floor(vista, p.xz()) {
                p.y = y;
            }
        }
        smoothed
    };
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
            if !current.is_empty() && (bank - prev_bank).abs() > 1.25 {
                continue;
            }
            let p = edge0 + inland * bank;
            if recipe.fields.town_at(p, recipe.town) < 0.10 {
                continue;
            }
            if let Some(y) = clear_lane(vista, obstacles, p, inland, half_w)
                && current.last().is_none_or(|prev| (y - prev.y).abs() < 0.35)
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
                segments.push(finalize(&current));
            }
            current.clear();
            prev_bank = prefer_bank;
        }
        x += step;
    }
    if current.len() >= 4 && current.first().unwrap().distance(*current.last().unwrap()) >= min_len
    {
        segments.push(finalize(&current));
    }
    segments
}

/// Trace a walkable arched path strictly along a bridge deck and parapet approaches,
/// stopping clear of the quay carriageway so cars never drive through bridge walkers.
fn trace_bridge_path(vista: &Vista, key: u32, car_pts: &[Vec2]) -> Option<Vec<Vec3>> {
    let span = vista.span(key, 0.)?;
    let reach = (span.length * 0.5 - 0.35).max(2.0);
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
    // Trim bridge ends that come within 1.65 m of any quay carriageway path.
    while pts
        .first()
        .is_some_and(|p| car_pts.iter().any(|c| c.distance(p.xz()) < 1.65))
    {
        pts.remove(0);
    }
    while pts
        .last()
        .is_some_and(|p| car_pts.iter().any(|c| c.distance(p.xz()) < 1.65))
    {
        pts.pop();
    }
    (pts.len() >= 5).then_some(pts)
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
            axis: part.vertices[..side]
                .iter()
                .map(|v| v.position[0])
                .collect(),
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
    // Rich tailored wool evening coats (charcoal, navy, burgundy, tweed brown, loden, camel trench, slate, plum).
    const COATS: [u32; 8] = [
        0x343844, 0x2c3b54, 0x622b36, 0x524034, 0x35463b, 0x7c6248, 0x4b4c56, 0x42323e,
    ];
    rgb(COATS[(u * COATS.len() as f32).min(7.0) as usize])
}

fn accent_palette(u: f32) -> [f32; 4] {
    // Scarves & wet rain umbrellas: wine red, maritime navy, hunter green, camel gold, plum, warm grey.
    const ACCENTS: [u32; 6] = [0x8c2e38, 0x2c4868, 0x2e5846, 0xa87e54, 0x5a344e, 0x6c655c];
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
    let has_town = (recipe.town >= 0.12 || recipe.fields.town.iter().any(|&v| v >= 120))
        && vista
            .instances
            .iter()
            .any(|i| matches!(i.piece, Piece::Wall { .. }));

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
    let quay_obstacles = collect_quay_obstacles(vista, sea.unwrap_or(-site.drop));
    populate_traffic(vista, &quay_obstacles, recipe, site, seed, &mut plan);

    // 4. Townspeople: solo walkers, couples, groups, umbrella carriers, bridge
    //    crossers, river-wall leaners, and cafe patrons — strictly separated from car lanes.
    populate_people(vista, &quay_obstacles, recipe, site, seed, &mut plan);

    // 5. Wind-bent chimney smoke rising from actual rooftop brick chimney stacks.
    populate_smoke(vista, recipe, seed, &mut plan);

    // 6. Distant valley night express train gliding across the dark foothills.
    if recipe.relief >= 0.15 {
        populate_train(
            panorama_land,
            recipe,
            site,
            seed,
            sea.unwrap_or(-site.drop),
            &mut plan,
        );
    }

    plan
}

#[allow(clippy::too_many_arguments)]
fn add_shadow(
    plan: &mut Plan,
    c0: [f32; 4],
    c1: [f32; 4],
    shape: [f32; 4],
    c3: [f32; 4],
    seed: f32,
) {
    plan.fx_quads.push(inst(
        c0,
        c1,
        shape,
        c3,
        [0.02, 0.02, 0.03, shape[2]],
        [0.0; 4],
        [FX_SHADOW, 0.0, seed, 0.0],
    ));
}

fn populate_traffic(
    vista: &Vista,
    obstacles: &[(Vec2, f32)],
    recipe: &Landscape,
    site: Site,
    seed: u32,
    plan: &mut Plan,
) {
    // Primary quay carriageway: runs cleanly along bank ≈ 3.72 m well clear of
    // riverside pine planters (bank ≈ 1.93 m) and shopfront awnings, sweeping gently
    // inland behind bridge approaches and street furniture so cars stay on long,
    // continuous runs instead of popping on short mid-quay stubs.
    let car_offsets = &[
        0.0, 0.22, -0.15, 0.45, -0.28, 0.72, -0.45, 1.05, 1.45, 1.90, 2.35,
    ];
    let mut road_segs = trace_quay_segments(
        vista,
        obstacles,
        recipe,
        site,
        seed,
        3.72,
        car_offsets,
        0.84,
        36.0,
    );
    if road_segs.is_empty() {
        road_segs = trace_quay_segments(
            vista,
            obstacles,
            recipe,
            site,
            seed,
            3.72,
            car_offsets,
            0.84,
            20.0,
        );
    }

    // No two neighbours share a body.
    let body = |car: u32| (seed.wrapping_add(car) % cars::VARIANTS as u32) as f32;
    let mut car_id = 0u32;
    let mut bike_id = 0u32;
    for (seg_idx, pts) in road_segs.iter().enumerate() {
        let Some(span) = plan.push_path(pts, 1.5) else {
            continue;
        };
        // One-way flow along the narrow historic quay carriageway prevents head-on overlap.
        let dir = if seg_idx.is_multiple_of(2) {
            1.0_f32
        } else {
            -1.0
        };
        let cycle = span.length + 14.0;
        let n_cars = ((span.length / 34.0).round() as usize).clamp(1, 5);
        let spacing = cycle / n_cars as f32;
        for i in 0..n_cars {
            let k = 10_000 + car_id * 37;
            // Stagger car phases across the off-stage cycle so cars glide smoothly
            // through town and clear the far edge before re-entering.
            let s0 = (i as f32 + 0.14 + 0.32 * rnd(seed, k)) * spacing;
            let speed = dir * (4.8 + 1.4 * rnd(seed, k + 1));
            let color = car_palette(rnd(seed, k + 2));
            let scale = 0.96 + 0.08 * rnd(seed, k + 3);
            let c0 = [span.start as f32, span.count as f32, span.ds, speed];
            let c1 = [s0, 0.0, 0.0, scale];
            let c3 = [0.0, 0.0, 0.0, cycle];
            let (wide, long) = (cars::HALF_WIDTH * scale, cars::HALF_LENGTH * scale);
            plan.cars.push(inst(
                c0,
                c1,
                [0.0; 4],
                c3,
                color,
                [0.0; 4],
                [KIND_CAR, body(car_id), rnd(seed, k + 4), 1.0],
            ));
            // Underbody contact shadow
            add_shadow(
                plan,
                c0,
                c1,
                [1.30 * wide, 1.30 * long, 0.94, 0.0],
                c3,
                rnd(seed, k + 5),
            );
            // Additive wet-road headlight cones & ruby-red taillight reflection streaks
            plan.glow_quads.push(inst(
                c0,
                c1,
                [0.0, wide, long, 1.0],
                c3,
                [1.0, 0.80, 0.48, 1.0],
                [1.0, 0.14, 0.10, 1.0],
                [FX_CAR_LIGHTS, 0.0, rnd(seed, k + 6), 1.0],
            ));
            car_id += 1;
        }

        // Vintage cyclists gliding smoothly along the inner edge of the quay road,
        // staggered well clear of cars.
        let n_bikes = ((span.length / 32.0).round() as usize).clamp(1, 4);
        let b_space = span.length / n_bikes as f32;
        for i in 0..n_bikes {
            let k = 20_000 + bike_id * 41;
            let b_dir = if i.is_multiple_of(2) { dir } else { -dir };
            let s0 = (i as f32 + 0.64 + 0.16 * rnd(seed, k)) * b_space;
            let speed = b_dir * (3.0 + 0.8 * rnd(seed, k + 1));
            let lat = if b_dir * dir > 0.0 { 0.46 } else { -0.46 };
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
                [0.36, 0.96, 0.60, 0.0],
                [0.0; 4],
                rnd(seed, k + 6),
            );
            // Cyclist dynamo lamp pool & tiny red tail glint on wet cobbles
            plan.glow_quads.push(inst(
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

    // On narrower or obstacle-dense quay seeds where 18 m car lanes break up, cyclists
    // weave around planters/benches along shorter cobble stretches (half-width 0.40 m).
    if plan.cyclists.is_empty() {
        let bike_segs = trace_quay_segments(
            vista,
            obstacles,
            recipe,
            site,
            seed,
            3.50,
            &[0.0, 0.25, -0.25, 0.50, -0.50, 0.75, -0.75, 1.0, -1.0],
            0.40,
            10.0,
        );
        for (seg_idx, pts) in bike_segs.iter().enumerate() {
            let Some(span) = plan.push_path(pts, 1.5) else {
                continue;
            };
            let dir = if seg_idx.is_multiple_of(2) {
                1.0_f32
            } else {
                -1.0
            };
            let n_bikes = ((span.length / 22.0).round() as usize).clamp(1, 3);
            let b_space = span.length / n_bikes as f32;
            for i in 0..n_bikes {
                let k = 22_000 + bike_id * 41;
                let s0 = (i as f32 + 0.35 + 0.30 * rnd(seed, k)) * b_space;
                let speed = dir * (3.0 + 0.8 * rnd(seed, k + 1));
                let c0 = [span.start as f32, span.count as f32, span.ds, speed];
                let c1 = [s0, 0.0, 0.0, 0.96 + 0.08 * rnd(seed, k + 2)];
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
                    [0.36, 0.96, 0.60, 0.0],
                    [0.0; 4],
                    rnd(seed, k + 6),
                );
                plan.glow_quads.push(inst(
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
    }

    // Secondary inner town avenue behind the waterfront row (adds traffic depth
    // glimpsed down cross-streets and from higher vantage points).
    let inner_segs = trace_quay_segments(
        vista,
        obstacles,
        recipe,
        site,
        seed,
        14.6,
        &[0.0, 0.6, -0.6, 1.2, -1.2, 1.8, -1.8],
        0.84,
        28.0,
    );
    for pts in inner_segs.iter().take(2) {
        let Some(span) = plan.push_path(pts, 1.8) else {
            continue;
        };
        let cycle = span.length + 14.0;
        let n = ((span.length / 36.0).round() as usize).clamp(1, 2);
        for i in 0..n {
            let k = 15_000 + car_id * 37;
            let s0 = (i as f32 + 0.3 + 0.4 * rnd(seed, k)) * (cycle / n as f32);
            let speed = -(4.4 + 1.2 * rnd(seed, k + 1));
            let c0 = [span.start as f32, span.count as f32, span.ds, speed];
            let c1 = [s0, 0.0, 0.0, 1.0];
            let c3 = [0.0, 0.0, 0.0, cycle];
            plan.cars.push(inst(
                c0,
                c1,
                [0.0; 4],
                c3,
                car_palette(rnd(seed, k + 2)),
                [0.0; 4],
                [KIND_CAR, body(car_id), rnd(seed, k + 3), 1.0],
            ));
            plan.glow_quads.push(inst(
                c0,
                c1,
                [0.0, cars::HALF_WIDTH, cars::HALF_LENGTH, 0.95],
                c3,
                [1.0, 0.80, 0.48, 1.0],
                [1.0, 0.14, 0.10, 1.0],
                [FX_CAR_LIGHTS, 0.0, rnd(seed, k + 4), 1.0],
            ));
            car_id += 1;
        }
        // If no quay bike lane fit at all, place cyclists cleanly on the inner town avenue too.
        if plan.cyclists.is_empty() {
            for i in 0..2 {
                let k = 24_000 + bike_id * 41;
                let s0 = (i as f32 + 0.45) * (span.length * 0.5);
                let speed = 3.1 + 0.6 * rnd(seed, k + 1);
                let c0 = [span.start as f32, span.count as f32, span.ds, speed];
                let c1 = [s0, 0.48, 0.0, 0.98];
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
                    [0.36, 0.96, 0.60, 0.0],
                    [0.0; 4],
                    rnd(seed, k + 6),
                );
                plan.glow_quads.push(inst(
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
    }
}

fn collect_vehicle_points(rows: &[Instance], paths: &[[f32; 4]]) -> Vec<Vec2> {
    let mut pts = Vec::new();
    for row in rows {
        let start = row.transform.x_axis.x.round() as usize;
        let count = row.transform.x_axis.y.round() as usize;
        if count < 2 {
            continue;
        }
        let end = (start + count).min(paths.len());
        let lat = row.transform.y_axis.y;
        let slice = &paths[start..end];
        for i in 0..slice.len() {
            let p = vec2(slice[i][0], slice[i][2]);
            let shifted = if lat.abs() > 1e-4 && slice.len() >= 2 {
                let a = slice[i.saturating_sub(1)];
                let b = slice[(i + 1).min(slice.len() - 1)];
                let fwd = vec2(b[0] - a[0], b[2] - a[2]).normalize_or_zero();
                let right = vec2(fwd.y, -fwd.x);
                p + right * lat
            } else {
                p
            };
            pts.push(shifted);
        }
    }
    pts
}

fn span_clears_cars(paths: &[[f32; 4]], span: PathSpan, lat: f32, car_pts: &[Vec2]) -> bool {
    let start = span.start as usize;
    let end = (start + span.count as usize).min(paths.len());
    let slice = &paths[start..end];
    if slice.len() < 2 {
        return false;
    }
    for i in 0..slice.len() {
        let p = vec2(slice[i][0], slice[i][2]);
        let a = slice[i.saturating_sub(1)];
        let b = slice[(i + 1).min(slice.len() - 1)];
        let fwd = vec2(b[0] - a[0], b[2] - a[2]).normalize_or_zero();
        let right = vec2(fwd.y, -fwd.x);
        // Ping-pong walkers flip `fwd` on the return trip, so both +lat and -lat must clear cars.
        for sgn in [-1.0_f32, 1.0] {
            let q = p + right * (lat * sgn);
            if car_pts.iter().any(|c| c.distance(q) < 1.32) {
                return false;
            }
        }
    }
    true
}

fn populate_people(
    vista: &Vista,
    quay_obstacles: &[(Vec2, f32)],
    recipe: &Landscape,
    site: Site,
    seed: u32,
    plan: &mut Plan,
) {
    let car_pts = collect_vehicle_points(&plan.cars, &plan.paths);
    let bike_pts = collect_vehicle_points(&plan.cyclists, &plan.paths);
    // Keep every pedestrian walkway well clear of car carriageways (1.35 m buffer around
    // every car centerline) as well as trees/planters, so cars never drive through walkers.
    let mut ped_obstacles: Vec<(Vec2, f32)> = quay_obstacles
        .iter()
        .map(|&(p, r)| (p, (r * 0.72).max(0.22)))
        .collect();
    for &c in &car_pts {
        ped_obstacles.push((c, 1.36));
    }

    let mut pid = 0u32;
    let spawn_walker = |plan: &mut Plan,
                        span: PathSpan,
                        s0: f32,
                        lat: f32,
                        speed: f32,
                        ping_pong: bool,
                        umbrella: bool,
                        k: u32| {
        let safe_lat = if span_clears_cars(&plan.paths, span, lat, &car_pts) {
            lat
        } else if span_clears_cars(&plan.paths, span, 0.0, &car_pts) {
            0.0
        } else {
            return;
        };
        let scale = 0.94 + 0.12 * rnd(seed, k);
        let walk_freq = 1.65 + 0.30 * rnd(seed, k + 1);
        let phase = rnd(seed, k + 2) * TAU;
        let pp = if ping_pong { 1.0 } else { 0.0 };
        let c0 = [span.start as f32, span.count as f32, span.ds, speed];
        let c1 = [s0, safe_lat, 0.0, scale];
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
            [0.34 * scale, 0.36 * scale, 0.58, pp],
            [0.0; 4],
            rnd(seed, k + 6),
        );
    };

    // 4a. Dedicated pedestrian zones strictly separated from the carriageway:
    //     riverside promenade (bank ≈ 1.62 m), shopfront pavement (bank ≈ 5.15 m),
    //     and inner pedestrian lane behind the waterfront row (bank ≈ 10.8 m).
    for (lane_idx, (prefer, offs, density)) in [
        (
            1.62_f32,
            &[0.0, -0.16, 0.16, -0.28, 0.32, 0.52][..],
            14usize,
        ),
        (
            5.15_f32,
            &[0.0, 0.25, -0.22, 0.55, 0.85, -0.42][..],
            14usize,
        ),
        (10.8_f32, &[0.0, 0.5, -0.5, 1.0, -1.0, 1.5][..], 8usize),
    ]
    .into_iter()
    .enumerate()
    {
        let segs = trace_quay_segments(
            vista,
            &ped_obstacles,
            recipe,
            site,
            seed,
            prefer,
            offs,
            0.26,
            8.0,
        );
        let total_len: f32 = segs
            .iter()
            .map(|p| p.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>())
            .sum();
        if total_len < 6.0 {
            continue;
        }
        for pts in &segs {
            let Some(span) = plan.push_path(pts, 1.35) else {
                continue;
            };
            let share = ((span.length / total_len) * density as f32)
                .round()
                .max(1.0) as usize;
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
                    spawn_walker(plan, span, s0, -0.24, speed, ping_pong, umb_a, k);
                    spawn_walker(
                        plan,
                        span,
                        (s0 + 0.16).clamp(pad, span.length - pad),
                        0.24,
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
                    spawn_walker(plan, span, s0, -0.26, speed, ping_pong, umb, k);
                    spawn_walker(
                        plan,
                        span,
                        (s0 + 0.22).clamp(pad, span.length - pad),
                        0.24,
                        speed,
                        ping_pong,
                        false,
                        k + 19,
                    );
                    spawn_walker(
                        plan,
                        span,
                        (s0 - 0.65).clamp(pad, span.length - pad),
                        0.05,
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
                    let lat = (rnd(seed, k + 14) - 0.5) * 0.24;
                    spawn_walker(plan, span, s0, lat, speed, ping_pong, umb, k);
                    pid += 1;
                    g_idx += 1;
                }
            }
        }
    }

    // 4b. Bridge walkers crossing the arched stone/garden bridges (front and center in 09-city!),
    //     staying on the arched deck clear of the quay carriageway.
    for lot in vista.parcels.iter().filter(|p| p.kind == "bridge") {
        let Some(pts) = trace_bridge_path(vista, lot.key, &car_pts) else {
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
    let static_clear = |p: Vec2| -> bool {
        car_pts.iter().all(|c| c.distance(p) > 1.48)
            && bike_pts.iter().all(|b| b.distance(p) > 0.90)
    };
    let spawn_static =
        |plan: &mut Plan, pos: Vec3, yaw: f32, activity: f32, umbrella: bool, k: u32| {
            if !static_clear(pos.xz()) {
                return;
            }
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
                [0.35 * scale, 0.35 * scale, 0.60, 0.0],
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
    let mut cafe_spots: Vec<Vec2> = Vec::new();
    for (idx, &table) in cafe_tables.iter().enumerate() {
        let k = 65_000 + idx as u32 * 47;
        if rnd(seed, k) > 0.68 || cafe_placed >= 12 {
            continue;
        }
        let ground_y = table.y - 0.72;
        // Seat a pair facing EACH OTHER across one table, or one seated + one standing nearby.
        // Never seat backs touching between adjacent tables (< 0.92 m).
        let left_p = vec3(table.x - 0.57, ground_y, table.z - 0.03);
        let right_p = vec3(table.x + 0.57, ground_y, table.z + 0.03);
        let left_ok = cafe_spots.iter().all(|q| q.distance(left_p.xz()) > 0.92);
        let right_ok = cafe_spots.iter().all(|q| q.distance(right_p.xz()) > 0.92);
        if left_ok && right_ok && rnd(seed, k + 1) < 0.65 {
            // Pair conversing across the marble table (facing +X and -X respectively).
            spawn_static(
                plan,
                left_p,
                std::f32::consts::FRAC_PI_2 + (rnd(seed, k + 8) - 0.5) * 0.22,
                ACT_SEATED,
                false,
                k + 13,
            );
            spawn_static(
                plan,
                right_p,
                -std::f32::consts::FRAC_PI_2 + (rnd(seed, k + 9) - 0.5) * 0.22,
                ACT_SEATED,
                false,
                k + 29,
            );
            cafe_spots.push(left_p.xz());
            cafe_spots.push(right_p.xz());
            cafe_placed += 2;
            pid += 2;
        } else if left_ok || right_ok {
            let s = if right_ok && (!left_ok || rnd(seed, k + 2) > 0.5) {
                1.0
            } else {
                -1.0
            };
            let standing_guest = rnd(seed, k + 9) < 0.45;
            let pos = if standing_guest {
                vec3(table.x + s * 0.78, ground_y, table.z + 0.42)
            } else if s > 0. {
                right_p
            } else {
                left_p
            };
            let yaw = if standing_guest {
                (-s * 0.9) + (rnd(seed, k + 8) - 0.5) * 0.4
            } else {
                -s * std::f32::consts::FRAC_PI_2 + (rnd(seed, k + 8) - 0.5) * 0.22
            };
            spawn_static(
                plan,
                pos,
                yaw,
                if standing_guest {
                    ACT_STAND
                } else {
                    ACT_SEATED
                },
                false,
                k + 19,
            );
            cafe_spots.push(pos.xz());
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
        let p = vec2(x, zr - wr - 5.05);
        if recipe.fields.town_at(p, recipe.town) < 0.20
            || !static_clear(p)
            || placed_static.iter().any(|q| q.distance(p) < 4.5)
            || cafe_tables.iter().any(|t| t.xz().distance(p) < 2.2)
        {
            continue;
        }
        let Some(y) = dry_floor(vista, p) else {
            continue;
        };
        let p2 = p + vec2(0.76, -0.10);
        if !static_clear(p2) {
            continue;
        }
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
    // Three wooden river launches spaced cleanly across cameras 10, 09, and 11,
    // staying inside the navigable bridge arches.
    let boat_specs: &[(f32, f32, u32, f32)] = &[
        // (lane_offset_fraction, speed_mps, hull_color, start_fraction)
        (-0.16, 1.42, 0x4b291e, 0.305), // Whole launch + delicate V-wake framed in 10-street & left 09-city
        (0.16, -1.24, 0x1e3832, 0.555), // Open right-center river in 09-city
        (-0.14, 1.34, 0x22324a, 0.745), // Lower-right river in 11-mountains
    ];

    for (idx, &(frac, speed, hull_col, s_frac)) in boat_specs.iter().enumerate() {
        let mut best_pts: Vec<Vec3> = Vec::new();
        let mut pts = Vec::new();
        let mut x = -98.0_f32;
        while x <= 98.0 {
            let (zr, wr) = recipe.river_at(seed, site, x);
            let off = (wr * frac).clamp(-2.1, 2.1);
            let p = vec2(x, zr + off);
            if vista.terrain(p).is_some_and(|(bed, _)| sea - bed > 0.42) {
                pts.push(vec3(p.x, sea, p.y));
            } else if pts.len() > best_pts.len() {
                best_pts = std::mem::take(&mut pts);
            } else {
                pts.clear();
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
        // Paired narrow Kelvin V-wake + warm lantern water reflection ribbon
        plan.wakes.push(inst(
            c0,
            c1,
            [14.5, 2.85, 3.4, sea],
            [0.0; 4],
            rgb(recipe.lights),
            [1.0, 0.72, 0.36, 1.0],
            [FX_BOAT_WAKE, 0.0, rnd(seed, k + 3), 1.0],
        ));
    }
}

fn populate_smoke(vista: &Vista, recipe: &Landscape, seed: u32, plan: &mut Plan) {
    if recipe.town < 0.12 && !recipe.fields.town.iter().any(|&v| v >= 120) {
        return;
    }
    // Survey actual brick chimney stacks (`Piece::Cornice`, `course[0] == 8.0` = `cover::BRICK`).
    let mut stacks: Vec<Vec3> = vista
        .instances
        .iter()
        .filter(|i| {
            i.piece == Piece::Cornice
                && (i.course[0] - 8.0).abs() < 0.01
                && i.transform.w_axis.z < -22.0
                && i.transform.w_axis.x.abs() < 92.0
                && recipe.fields.town_at(
                    vec2(i.transform.w_axis.x, i.transform.w_axis.z),
                    recipe.town,
                ) >= 0.12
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
    let wind_x = 0.78 + 0.25 * (rnd(seed, 99_001) - 0.5);
    let wind_z = 0.26 + 0.18 * (rnd(seed, 99_002) - 0.5);
    const PUFFS: usize = 18;
    for (ci, &top) in chosen.iter().enumerate() {
        let ck = 100_000 + ci as u32 * 97;
        let rise = 6.5 + 3.8 * rnd(seed, ck);
        let life = 9.5 + 4.0 * rnd(seed, ck + 1);
        let density = 0.17 + 0.09 * rnd(seed, ck + 2);
        for p in 0..PUFFS {
            let phase = (p as f32 + rnd(seed, ck + 10 + p as u32) * 0.42) / PUFFS as f32;
            plan.fx_quads.push(inst(
                [top.x, top.y, top.z, rise],
                [wind_x, wind_z, life, phase],
                [0.26, 1.75 + 0.55 * rnd(seed, ck + 3), density, p as f32],
                [0.0; 4],
                [0.74, 0.76, 0.82, density],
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
        .max_by(|a, b| {
            a.transform
                .y_axis
                .length()
                .total_cmp(&b.transform.y_axis.length())
        })
        .map(|i| {
            let p = i.transform.w_axis.truncate();
            vec3(p.x, p.y + i.transform.y_axis.length() * 0.35, p.z)
        });
    let hub = spire.unwrap_or_else(|| {
        // Fallback: highest roof on the north town side.
        vista
            .instances
            .iter()
            .filter(|i| {
                matches!(i.piece, Piece::Roof | Piece::Wall { .. }) && i.transform.w_axis.z < -25.0
            })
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
        let dir = if i.is_multiple_of(5) { -1.0 } else { 1.0 };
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

// Exact match to `woods()` in outskirts.rs / vista.wgsl so the railway alignment
// prefers forested mid-slope stretches where real trees naturally screen parts of the train.
fn hillside_grain(p: Vec2) -> f32 {
    let mut k = (vec3(p.x, p.y, p.x) * vec3(0.1031, 0.1099, 0.1371)).fract_gl();
    k += Vec3::splat(k.dot(vec3(k.y, k.z, k.x) + 33.33));
    let v = (k.x + k.y) * k.z;
    v - v.floor()
}

fn hillside_fibres(p: Vec2) -> f32 {
    let i = p.floor();
    let f = p - i;
    let t = f * f * (3.0 - 2.0 * f);
    let mix = |a: f32, b: f32, w: f32| a + (b - a) * w;
    mix(
        mix(hillside_grain(i), hillside_grain(i + Vec2::X), t.x),
        mix(
            hillside_grain(i + Vec2::Y),
            hillside_grain(i + Vec2::ONE),
            t.x,
        ),
        t.y,
    )
}

fn hillside_woods(p: Vec2, height: f32, forest: f32) -> bool {
    let n = 0.55 * hillside_fibres(p * 0.0113 + 12.0)
        + 0.30 * hillside_fibres(p * 0.034 + 5.0)
        + 0.15 * hillside_fibres(p * 0.11 + 71.0);
    let line = height + 40.0 * (hillside_fibres(p * 0.021 + 33.0) - 0.5);
    forest > 0.0 && n > 0.66 - 0.34 * forest && height > 2.5 && line < 71.0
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
    // Fit one smooth, constant-grade railway cut following the northern foothills'
    // broad contour. Elevation is strictly linear `y(x) = h_mid + grade * x` and `z(x)`
    // is heavily smoothed (radius ~14 m, curve dot > 0.999) so the carriages glide along
    // an even hillside cut without zigzags or floating, while ridges and conifer stands
    // naturally hide sections of the passing train.
    let eye = vec3(site.center.x, 1.9, site.center.y - site.half.y);
    let x_min = -220.0_f32;
    let x_max = 260.0_f32;
    let samples = 121usize;
    let dx = (x_max - x_min) / (samples - 1) as f32;
    let mut best_track: Option<(Vec<Vec3>, f32)> = None;
    let mut best_score = f32::NEG_INFINITY;

    for h_step in 0..9 {
        let h_mid = sea + 20.5 + h_step as f32 * 1.8;
        for &grade in &[-0.010_f32, -0.005, 0.0, 0.005, 0.010] {
            let mut raw_z = vec![f32::NAN; samples];
            for (s, slot) in raw_z.iter_mut().enumerate() {
                let fx = x_min + s as f32 * dx;
                let fy = h_mid + grade * fx;
                // Find the viewer-facing (southernmost) hillside crossing at elevation fy.
                let mut z = -155.0_f32;
                let mut prev_gy = ground.at(vec2(fx, z));
                let mut hit = None;
                let mut closest_z = None;
                let mut closest_err = f32::INFINITY;
                while z > -440.0 {
                    let nz = z - 2.0;
                    let gy = ground.at(vec2(fx, nz));
                    if prev_gy <= fy && gy >= fy {
                        let frac = ((fy - prev_gy) / (gy - prev_gy).max(1e-4)).clamp(0.0, 1.0);
                        hit = Some(z - 2.0 * frac);
                        break;
                    }
                    let e = (gy - fy).abs();
                    if e < closest_err && e < 4.5 {
                        closest_err = e;
                        closest_z = Some(nz);
                    }
                    prev_gy = gy;
                    z = nz;
                }
                if let Some(zc) = hit.or(closest_z) {
                    *slot = zc;
                }
            }
            // Fill any missing gully samples by linear interpolation between valid anchors.
            let valid: Vec<usize> = raw_z
                .iter()
                .enumerate()
                .filter_map(|(i, v)| v.is_finite().then_some(i))
                .collect();
            if valid.len() < samples / 3 {
                continue;
            }
            let first = valid[0];
            let first_z = raw_z[first];
            raw_z[..first].fill(first_z);
            let last = *valid.last().unwrap();
            let last_z = raw_z[last];
            raw_z[last + 1..].fill(last_z);
            for w in valid.windows(2) {
                let (a, b) = (w[0], w[1]);
                let (za, zb) = (raw_z[a], raw_z[b]);
                for (offset, slot) in raw_z[(a + 1)..b].iter_mut().enumerate() {
                    let t = (offset + 1) as f32 / (b - a) as f32;
                    *slot = za + (zb - za) * t;
                }
            }
            // Moderate smoothing + strict discrete curvature projection (`|d2z| <= 0.18`
            // per 4 m step -> min curve radius ~89 m, tangent dot > 0.998) keeps the cut
            // hugging broad convex slopes without zigzags or cutting through hills.
            let mut base_z = raw_z;
            let mut tmp_z = base_z.clone();
            for _ in 0..8 {
                tmp_z[0] = base_z[0];
                tmp_z[samples - 1] = base_z[samples - 1];
                for (dst, win) in tmp_z[1..(samples - 1)].iter_mut().zip(base_z.windows(3)) {
                    *dst = 0.25 * win[0] + 0.50 * win[1] + 0.25 * win[2];
                }
                std::mem::swap(&mut base_z, &mut tmp_z);
            }
            for _ in 0..120 {
                tmp_z.copy_from_slice(&base_z);
                for (dst, win) in tmp_z[1..(samples - 1)].iter_mut().zip(base_z.windows(3)) {
                    let d2 = win[0] - 2.0 * win[1] + win[2];
                    let excess = d2 - d2.clamp(-0.18, 0.18);
                    *dst = win[1] + 0.45 * excess;
                }
                std::mem::swap(&mut base_z, &mut tmp_z);
            }

            // Test slight uphill/downhill shelf offsets (+Z moves slightly viewer-ward onto
            // the open slope face so carriages aren't buried inside convex hillside spurs).
            for &z_bias in &[-2.0_f32, -0.5, 1.0, 2.5, 4.0, 5.5] {
                let mut on_cut = 0i32;
                let mut ridge_hidden = 0i32;
                let mut wooded = 0i32;
                let mut floating = 0i32;
                let mut floating_central = 0i32;
                let mut cur_run = 0usize;
                let mut cur_start = 0usize;
                let mut best_run = 0usize;
                let mut best_start = 0usize;

                for (s, &bz) in base_z.iter().enumerate() {
                    let fx = x_min + s as f32 * dx;
                    let fz = bz + z_bias;
                    let fy = h_mid + grade * fx;
                    let gy = ground.at(vec2(fx, fz));
                    let err = gy - fy;
                    let is_central = (-75.0..=75.0).contains(&fx);
                    if err < -1.45 {
                        floating += 1;
                        if is_central {
                            floating_central += 1;
                        }
                        cur_run = 0;
                        continue;
                    }
                    // At ~0.42 hillside scale the coach is 1.65 m tall: err > 0.50 m means
                    // the hillside spur genuinely hides the carriages behind the slope.
                    let mut los_blocked = err > 0.50;
                    if !los_blocked {
                        for k in 3..10 {
                            let frac = k as f32 / 10.0;
                            let rx = eye.x + (fx - eye.x) * frac;
                            let rz = eye.z + (fz - eye.z) * frac;
                            let ry = eye.y + (fy + 0.75 - eye.y) * frac;
                            if ground.at(vec2(rx, rz)) > ry + 0.25 {
                                los_blocked = true;
                                break;
                            }
                        }
                    }
                    if los_blocked {
                        ridge_hidden += 1;
                        cur_run = 0;
                    } else {
                        on_cut += 1;
                        if is_central {
                            if cur_run == 0 {
                                cur_start = s;
                            }
                            cur_run += 1;
                            if cur_run > best_run {
                                best_run = cur_run;
                                best_start = cur_start;
                            }
                        } else {
                            cur_run = 0;
                        }
                        if hillside_woods(vec2(fx, fz), fy - sea, recipe.forest) {
                            wooded += 1;
                        }
                    }
                }
                let open_run_m = best_run as f32 * dx;
                if on_cut < 12 || open_run_m < 24.0 {
                    continue;
                }
                let mid_idx = best_start + best_run / 2;
                let mid_x = x_min + mid_idx as f32 * dx;
                let mid_z = base_z[mid_idx] + z_bias;
                let mid_y = h_mid + grade * mid_x;
                let mid_d = (mid_z - eye.z).abs().max(100.0);
                let elev = (mid_y - eye.y) / mid_d;
                // Keep the cut cleanly above the foreground town roofs (~0.068) yet
                // nestled on the dark mid-slope below the hilltop treeline (~0.118).
                let elev_bonus = if (0.074..=0.110).contains(&elev) {
                    38.0
                } else if (0.066..=0.122).contains(&elev) {
                    14.0
                } else {
                    -28.0
                };
                let dist_bonus = if (220.0..=360.0).contains(&mid_d) {
                    16.0
                } else {
                    4.0
                };
                // Reward a generous continuous central stretch plus natural forest/ridge framing.
                let score = on_cut as f32 * 0.9
                    + open_run_m.min(110.0) * 1.35
                    + wooded.min(45) as f32 * 0.8
                    + ridge_hidden.min(40) as f32 * 0.6
                    + elev_bonus
                    + dist_bonus
                    - (mid_x.abs() * 0.25)
                    - floating as f32 * 5.0
                    - floating_central as f32 * 24.0;
                if score > best_score {
                    best_score = score;
                    let pts: Vec<Vec3> = (0..samples)
                        .map(|s| {
                            let fx = x_min + s as f32 * dx;
                            vec3(fx, h_mid + grade * fx, base_z[s] + z_bias)
                        })
                        .collect();
                    best_track = Some((pts, mid_x));
                }
            }
        }
    }
    let Some((pts, mid_x)) = best_track else {
        return;
    };
    let Some(span) = plan.push_path(&pts, 4.0) else {
        return;
    };

    // Match the hillside distance compression in outskirts.rs / vista.wgsl (`140 / r`)
    // so the distant express reads at true ~1 km scale rather than as a giant toy on the hill.
    let mid_idx = ((mid_x - x_min) / dx)
        .round()
        .clamp(0.0, (pts.len() - 1) as f32) as usize;
    let mid_r = vec2(pts[mid_idx].x, pts[mid_idx].z).length().max(200.0);
    let scale = (0.42 * 280.0 / mid_r).clamp(0.32, 0.46);
    let cars = 9usize;
    let car_gap = 18.25 * scale;
    let train_len = (cars - 1) as f32 * car_gap;

    // Exact arc-length position of the open central hillside window's midpoint.
    let mut mid_s = 0.0_f32;
    for w in pts[..=mid_idx].windows(2) {
        mid_s += w[0].distance(w[1]);
    }
    // Center the full 9-car consist across the visible open hillside cut right at t = 20 s,
    // while keeping the train completely off-track at t = 2 s and gone again by t = 40 s
    // (~76% away from view on a ~2.2-minute schedule).
    let lo_s = (train_len + 20.0).min(span.length * 0.5);
    let hi_s = (span.length - 44.0).max(lo_s);
    let target_s20 = (mid_s + 0.45 * train_len).clamp(lo_s, hi_s);
    let speed = ((target_s20 + 14.0) / 18.0)
        .max((span.length - target_s20 + train_len + 14.0) / 20.0)
        .clamp(13.0, 26.0);
    let cycle_len = 135.0 * speed;
    let head_s0 = (target_s20 - 20.0 * speed).rem_euclid(cycle_len);
    let lamp = rgb(recipe.lights);
    for i in 0..cars {
        let s0 = (head_s0 - i as f32 * car_gap).rem_euclid(cycle_len);
        let variant = if i == 0 {
            1.0 // locomotive with single white headlight
        } else if i + 1 == cars {
            2.0 // tail carriage with dim ruby markers
        } else {
            0.0 // dark sleeper/passenger carriage with faint warm window line
        };
        let c0 = [span.start as f32, span.count as f32, span.ds, speed];
        let c1 = [s0, 0.0, 0.0, scale];
        let c3 = [0.0, 0.0, 0.0, cycle_len];
        plan.train.push(inst(
            c0,
            c1,
            [variant, i as f32, 0.0, 0.0],
            c3,
            [0.08, 0.095, 0.13, 1.0],
            lamp,
            [KIND_TRAIN, variant, rnd(seed, 140_010 + i as u32), 1.0],
        ));
        if i == 0 {
            // Short pale-white locomotive headlight cone cast along the cut ahead of the engine.
            plan.train_beam.push(inst(
                c0,
                c1,
                [24.0 * scale, 3.2 * scale, 9.0 * scale, 1.0],
                c3,
                [0.96, 0.94, 0.88, 1.0],
                [0.0; 4],
                [FX_TRAIN_BEAM, 0.0, rnd(seed, 140_099), 1.0],
            ));
        }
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
                !a.train_beam.is_empty(),
                "missing locomotive headlight ground beam"
            );
            assert!(
                a.fx_quads.iter().any(|q| q.motion[0] == FX_SMOKE),
                "missing chimney smoke"
            );
            assert!(
                a.glow_quads.iter().any(|q| q.motion[0] == FX_CAR_LIGHTS),
                "missing wet-road light streaks"
            );

            // Train path stays at a smooth, constant gentle slope with no zigzags.
            {
                let loco = &a.train[0];
                let start = loco.transform.x_axis.x as usize;
                let count = loco.transform.x_axis.y as usize;
                let pts = &a.paths[start..start + count];
                let grades: Vec<f32> = pts
                    .windows(2)
                    .map(|w| {
                        let d = vec2(w[1][0] - w[0][0], w[1][2] - w[0][2])
                            .length()
                            .max(1e-3);
                        (w[1][1] - w[0][1]) / d
                    })
                    .collect();
                let mean_g = grades.iter().sum::<f32>() / grades.len() as f32;
                assert!(mean_g.abs() <= 0.015, "train slope too steep: {mean_g}");
                for &g in &grades {
                    assert!(
                        (g - mean_g).abs() < 0.005,
                        "train slope zigzags: {g} vs mean {mean_g}"
                    );
                }
                for w in pts.windows(3) {
                    let v0 = vec2(w[1][0] - w[0][0], w[1][2] - w[0][2]).normalize();
                    let v1 = vec2(w[2][0] - w[1][0], w[2][2] - w[1][2]).normalize();
                    assert!(
                        v0.dot(v1) > 0.996,
                        "train curve kinks horizontally: dot={}",
                        v0.dot(v1)
                    );
                }
                // Schedule keeps the train off-track at t = 2 s and t = 40 s, and gliding
                // visibly across the open central hillside cut at t = 20 s.
                let total = (count - 1) as f32 * loco.transform.x_axis.z;
                let speed = loco.transform.x_axis.w;
                let s0 = loco.transform.y_axis.x;
                let cycle = loco.transform.w_axis.w;
                assert!(cycle > total * 2.0, "train must be away most of the time");
                let s_t2 = (s0 + speed * 2.0).rem_euclid(cycle);
                let s_t20 = (s0 + speed * 20.0).rem_euclid(cycle);
                let tail_s0 = a.train.last().unwrap().transform.y_axis.x;
                let s_t40_tail = (tail_s0 + speed * 40.0).rem_euclid(cycle);
                assert!(
                    s_t2 > total,
                    "train should be away from view at t=2s (s={s_t2}, total={total})"
                );
                assert!(
                    s_t20 > 60.0 && s_t20 < total - 40.0,
                    "train should cross central valley at t=20s (s={s_t20}, total={total})"
                );
                assert!(
                    s_t40_tail > total,
                    "train should be gone again by t=40s (tail_s={s_t40_tail}, total={total})"
                );
                // Verify most carriages at t = 20 s sit visibly on the hillside cut, not buried.
                let ground = PanoramaGround::new(&land).unwrap();
                let mut visible_cars = 0usize;
                for car in &a.train {
                    let cs = (car.transform.y_axis.x + speed * 20.0).rem_euclid(cycle);
                    if cs <= total {
                        let idx = (cs / loco.transform.x_axis.z)
                            .round()
                            .clamp(0.0, (count - 1) as f32)
                            as usize;
                        let p = pts[idx];
                        let err = ground.at(vec2(p[0], p[2])) - p[1];
                        if (-1.55..=0.55).contains(&err) {
                            visible_cars += 1;
                        }
                    }
                }
                assert!(
                    visible_cars >= 4,
                    "too few train carriages visible on hillside cut at t=20s: {visible_cars}/{}",
                    a.train.len()
                );
            }

            // Every path sample is finite.
            for p in &a.paths {
                assert!(
                    p.iter().all(|v| v.is_finite()),
                    "non-finite path point {p:?}"
                );
            }
            // Every boat path sample stays inside deep river water.
            let sea = vista.water.parts[0].vertices[0].position[1];
            for boat in &a.boats {
                let start = boat.transform.x_axis.x as usize;
                let count = boat.transform.x_axis.y as usize;
                assert!(count >= 10);
                for pt in &a.paths[start..start + count] {
                    let (bed, _) = vista.terrain(vec2(pt[0], pt[2])).unwrap();
                    assert!(
                        sea - bed > 0.35,
                        "boat grounded at {pt:?} (depth {})",
                        sea - bed
                    );
                }
            }
            // Every car path stays clear of quay trees and planters.
            let trees: Vec<Vec2> = vista
                .instances
                .iter()
                .filter(|i| {
                    matches!(i.piece, Piece::Pine(_) | Piece::Broadleaf(_))
                        && i.transform.w_axis.z < -20.0
                        && i.transform.w_axis.z > -90.0
                        && i.transform.w_axis.y < sea + 5.0
                })
                .map(|i| i.transform.w_axis.truncate().xz())
                .collect();
            for car in &a.cars {
                let start = car.transform.x_axis.x as usize;
                let count = car.transform.x_axis.y as usize;
                for pt in &a.paths[start..start + count] {
                    let p = vec2(pt[0], pt[2]);
                    for &tree in &trees {
                        assert!(
                            p.distance(tree) > 1.38,
                            "car path at {p:?} clips quay tree at {tree:?} (dist {})",
                            p.distance(tree)
                        );
                    }
                }
            }
            // No car path may drive through any static or walking pedestrian.
            let car_pts = collect_vehicle_points(&a.cars, &a.paths);
            for person in &a.people {
                let count = person.transform.x_axis.y.round() as usize;
                if count < 2 {
                    let p = vec2(person.transform.w_axis.x, person.transform.w_axis.z);
                    for &c in &car_pts {
                        assert!(
                            c.distance(p) > 1.18,
                            "car at {c:?} drives through static pedestrian at {p:?} (dist {})",
                            c.distance(p)
                        );
                    }
                } else {
                    let start = person.transform.x_axis.x.round() as usize;
                    let lat = person.transform.y_axis.y;
                    let slice = &a.paths[start..start + count];
                    for i in 0..slice.len() {
                        let p = vec2(slice[i][0], slice[i][2]);
                        let pt_a = slice[i.saturating_sub(1)];
                        let pt_b = slice[(i + 1).min(slice.len() - 1)];
                        let fwd = vec2(pt_b[0] - pt_a[0], pt_b[2] - pt_a[2]).normalize_or_zero();
                        let right = vec2(fwd.y, -fwd.x);
                        for sgn in [-1.0_f32, 1.0] {
                            let q = p + right * (lat * sgn);
                            for &c in &car_pts {
                                assert!(
                                    c.distance(q) > 1.18,
                                    "car at {c:?} drives through walker at {q:?} (dist {})",
                                    c.distance(q)
                                );
                            }
                        }
                    }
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
        for zero_field in [false, true] {
            let mut spec = Landscape {
                town: 0.0,
                forest: 0.57,
                relief: 0.88,
                river: 12.0,
                ..Default::default()
            };
            if zero_field {
                let side = dream_scenery::vista::SIDE;
                spec.fields.town = vec![0; side * side];
            }
            let (site, vista, land) = hotel_vista(1737324, &spec);
            let plan = survey(&vista, &land, &spec, site, 1737324);
            assert!(
                plan.is_empty(),
                "town:0 (zero_field={zero_field}) must spawn no smoke or traffic"
            );
        }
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
