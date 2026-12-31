//! Simulates and draws the water directed by `crate::liquid`. Nothing here is
//! created until a rule first asks for water, and nothing runs once it is dry.
use super::{
    Frame, Tex, Use, gpu, init, pipeline,
    probe::{Mips, mips},
    reflections, storage,
};
use crate::{
    game::DT,
    geometry::hash,
    liquid::{FLAMES, Form, GATHERED, Liquid, SLABS, SOAKS, SPRINGS},
    wardrobe::{PALETTE, Part, SkinVertex, Wardrobe, model_id},
};
use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles, Vec4, Vec4Swizzles, vec2, vec3};
use rayon::prelude::*;

/// Drops at each quality tier.
pub(super) const DROPS: [u32; 4] = [28_000, 52_000, 96_000, 160_000];
const BLOCKS: u64 = 12_288;
const CLAIMS: u64 = 128 * 64 * 128;
const PUDDLE: u32 = 512;
const SUBSTEPS: u32 = 8;
/// Bodies of water that float when it is lifted, and the points of globe.wgsl.
const GLOBES: usize = 5;
const GLOBE_POINTS: u32 = 48 * 25;
const GLOBE_CORNERS: u32 = 48 * 24 * 6;
const ZSURFACE: gpu::TextureFormat = gpu::TextureFormat::R32Float;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Capsule {
    a: Vec4,
    b: Vec4,
    v: Vec4,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Sim {
    step: [f32; 4],
    water: [f32; 4],
    form: [f32; 4],
    look: [f32; 4],
    lift: [Vec4; GLOBES],
    source: [Vec4; SPRINGS],
    lamp: Vec4,
    feet: Vec4,
    count: [u32; 4],
    capsules: [Capsule; 16],
    slabs: [[Vec4; 2]; SLABS],
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Look {
    origin: Vec4,
    clock: [f32; 4],
    head: Vec4,
    lift: [Vec4; GLOBES],
    flames: [Vec4; FLAMES],
}
/// A drop's place in her, or a vertex of her surface.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Target {
    rest: Vec3,
    joints: u32,
    weights: u32,
    normal: u32,
    rank: f32,
    /// Negative in her hair, which hangs on more loosely than the rest.
    depth: f32,
}

fn fold(n: Vec3) -> u32 {
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-6);
    let sign = |v: f32| if v >= 0. { 1. } else { -1. };
    let [x, y] = if n.z >= 0. {
        [n.x, n.y]
    } else {
        [(1. - n.y.abs()) * sign(n.x), (1. - n.x.abs()) * sign(n.y)]
    };
    let q = |v: f32| (v.clamp(-1., 1.) * 32767.).round() as i16 as u16 as u32;
    q(x) | q(y) << 16
}

/// How deep the water lies under a point of the costume. Limbs are full. The
/// gown is a heavy falling sheet.
fn depth(kind: &str, v: &SkinVertex) -> f32 {
    if kind == "bridal" || kind == "dress" {
        return 0.036;
    }
    if kind == "hair" {
        return 0.024;
    }
    let at = |j: u8| match j {
        8 | 18 => 0.013,
        9..=14 | 19..=24 => 0.0075,
        7 | 17 => 0.030,
        6 | 16 => 0.040,
        25 => 0.046,
        26 | 33..=38 => 0.060,
        29 | 32 => 0.022,
        28 | 31 => 0.040,
        _ => 0.075,
    };
    v.joints
        .iter()
        .zip(v.weights)
        .map(|(&j, w)| at(j) * w)
        .sum::<f32>()
}

fn target(v: &SkinVertex, depth: f32) -> Target {
    let unorm = v.weights.map(|w| (w * 255.).round() as u8);
    Target {
        rest: v.pos.into(),
        joints: u32::from_le_bytes(v.joints),
        weights: u32::from_le_bytes(unorm),
        normal: fold(v.normal.into()),
        rank: 0.,
        depth,
    }
}

/// Fill the figure evenly by volume. The rank orders drops from hem to crown,
/// so that she rises out of her own feet. Also returns her volume in m³.
fn places(vertices: &[SkinVertex], indices: &[u16], parts: &[Part], n: u32) -> (Vec<Target>, f32) {
    let mut sum = 0.;
    let mut triangles = Vec::with_capacity(indices.len() / 3);
    let mut offset = 0;
    for p in parts {
        let end = offset + p.indices;
        if !matches!(p.kind.as_str(), "eye" | "brow" | "lash" | "shoe") {
            for &corners in indices[offset..end].as_chunks::<3>().0 {
                let v = corners.map(|i| &vertices[i as usize]);
                let [a, b, c] = v.map(|v| Vec3::from(v.pos));
                let d = v.map(|v| depth(&p.kind, v)).iter().sum::<f32>() / 3.;
                // Limbs taper towards their axis. A sheet does not.
                let taper = if d == 0.036 { 1. } else { 0.55 };
                sum += (b - a).cross(c - a).length() * 0.5 * d * taper;
                triangles.push((sum, corners, d, taper, p.kind == "hair"));
            }
        }
        offset = end;
    }
    if triangles.is_empty() {
        return (vec![], 0.);
    }
    let mut out: Vec<Target> = (0..n as usize)
        .into_par_iter()
        .map(|i| {
            let at = ((i as f64 * 0.618_033_988_749_894_9 + 0.5).fract() as f32) * sum;
            let (_, corners, d, taper, hair) = triangles[triangles
                .partition_point(|t| t.0 < at)
                .min(triangles.len() - 1)];
            let x = hash(4 * i).sqrt();
            let y = hash(4 * i + 1);
            let bary = [1. - x, x * (1. - y), x * y];
            let corner = corners.map(|i| &vertices[i as usize]);
            let mix = |f: fn(&SkinVertex) -> [f32; 3]| {
                corner
                    .iter()
                    .zip(bary)
                    .map(|(v, w)| Vec3::from(f(v)) * w)
                    .sum::<Vec3>()
            };
            let normal = mix(|v| v.normal).normalize_or(Vec3::Y);
            // The strongest corner is close enough. Triangles are small.
            let owner = corner[(0..3).max_by(|&a, &b| bary[a].total_cmp(&bary[b])).unwrap()];
            let u = hash(4 * i + 2);
            let inside = d * if taper == 1. {
                u
            } else {
                1. - (1. - u).powf(0.55)
            };
            let mut v = *owner;
            v.pos = (mix(|v| v.pos) - normal * (inside + 0.003)).into();
            v.normal = normal.into();
            target(&v, if hair { -inside.max(1e-4) } else { inside })
        })
        .collect();
    // Rank by height with a little disorder.
    let mut order: Vec<usize> = (0..out.len()).collect();
    let height = |i: &usize| out[*i].rest.y + 0.11 * (hash(i * 7 + 5) - 0.5);
    order.sort_unstable_by(|a, b| height(a).total_cmp(&height(b)));
    for (rank, &i) in order.iter().enumerate() {
        out[i].rank = rank as f32 / n as f32;
    }
    // Neighbours in her are neighbours in memory, which halves the solver's work.
    out.par_sort_by_cached_key(|t| {
        let q = ((t.rest + Vec3::splat(2.)) / 0.02).as_uvec3();
        (0..8).fold(0u32, |key, b| {
            key | (q.x >> b & 1) << (3 * b)
                | (q.y >> b & 1) << (3 * b + 1)
                | (q.z >> b & 1) << (3 * b + 2)
        })
    });
    (out, sum)
}

struct Group {
    pipeline: gpu::ComputePipeline,
    bind: gpu::BindGroup,
}
fn group(
    d: &gpu::Device,
    name: &str,
    layout: &gpu::BindGroupLayout,
    bound: &[(u32, &gpu::Buffer)],
) -> gpu::BindGroup {
    let entries: Vec<_> = bound
        .iter()
        .map(|(binding, buffer)| gpu::BindGroupEntry {
            binding: *binding,
            resource: buffer.as_entire_binding(),
        })
        .collect();
    d.create_bind_group(&gpu::BindGroupDescriptor {
        label: Some(name),
        layout,
        entries: &entries,
    })
}
impl Group {
    fn new(
        d: &gpu::Device,
        shader: &gpu::ShaderModule,
        name: &str,
        bound: &[(u32, &gpu::Buffer)],
    ) -> Self {
        let pipeline = d.create_compute_pipeline(&gpu::ComputePipelineDescriptor {
            label: Some(name),
            layout: None,
            module: shader,
            entry_point: Some(name),
            compilation_options: Default::default(),
            cache: None,
        });
        let bind = group(d, name, &pipeline.get_bind_group_layout(0), bound);
        Self { pipeline, bind }
    }
    fn run(&self, r: &mut gpu::ComputePass, groups: u32) {
        r.set_pipeline(&self.pipeline);
        r.set_bind_group(0, &self.bind, &[]);
        r.dispatch_workgroups(groups, 1, 1);
    }
    fn run_blocks(&self, r: &mut gpu::ComputePass, plan: &gpu::Buffer) {
        r.set_pipeline(&self.pipeline);
        r.set_bind_group(0, &self.bind, &[]);
        r.dispatch_workgroups_indirect(plan, 0);
    }
}

struct Buffers {
    sim: gpu::Buffer,
    pos: gpu::Buffer,
    vel: gpu::Buffer,
    affine: gpu::Buffer,
    density: gpu::Buffer,
    aims: gpu::Buffer,
    targets: gpu::Buffer,
    bones: gpu::Buffer,
    claims: gpu::Buffer,
    blocks: gpu::Buffer,
    plan: gpu::Buffer,
    fresh: gpu::Buffer,
    cells: gpu::Buffer,
    puddle: gpu::Buffer,
    /// The floor before and after the last tick, taking turns.
    pools: [gpu::Buffer; 2],
    filled: gpu::Buffer,
    surface: gpu::Buffer,
    subs: Vec<gpu::Buffer>,
}

struct Figure {
    actor: usize,
    indices: gpu::Buffer,
    lod_indices: gpu::Buffer,
    vertices: gpu::Buffer,
    count: u32,
    lod_count: u32,
    points: u32,
    spacing: f32,
    /// The water floats in globes, or did before it fell.
    floats: bool,
    /// A surface of hers or a globe holds most of the water.
    held: bool,
    /// Behind her eyes, before she is posed.
    head: Vec3,
    /// Rest-pose bounding sphere `(center, radius)` for each bone's vertices
    /// (`radius < 0` when empty), so posed world bounds stay exact in any pose.
    joint_spheres: [(Vec3, f32); PALETTE],
}

pub(super) struct Fluid {
    drops: u32,
    scene: u32,
    run: u32,
    tick: u32,
    posed: bool,
    figure: Figure,
    b: Buffers,
    mark: Group,
    aim: Group,
    wipe: Group,
    scatter: Group,
    settle: Group,
    gather: Vec<Group>,
    fill: Group,
    soak: [Group; 2],
    palette: [[Mat4; PALETTE]; 2],
    /// Pose from the last tick that actually ran the MPM solver (used for drift
    /// when the grid sleeps between calm standing steps).
    sim_bones: [Mat4; PALETTE],
    sim_lag: u32,
    calm: bool,
    touched: bool,
    /// Conservative world-space AABB of the active water when tightly bounded.
    bounds: Option<(Vec3, Vec3)>,
    site: Vec3,
    /// Which pool the last tick wrote.
    wet: usize,
    look: gpu::Buffer,
    draw: Draw,
}

/// Portable limits are generous enough almost everywhere. Without them the
/// rules still run and simply leave the room dry.
pub(super) fn supported(d: &gpu::Device, adapter: &gpu::Adapter) -> bool {
    let l = d.limits();
    adapter
        .get_downlevel_capabilities()
        .flags
        .contains(gpu::DownlevelFlags::COMPUTE_SHADERS | gpu::DownlevelFlags::INDIRECT_EXECUTION)
        && l.max_storage_buffers_per_shader_stage >= 8
        && l.max_storage_buffer_binding_size >= BLOCKS * 64 * 16
        && l.max_compute_invocations_per_workgroup >= 64
}

fn module(d: &gpu::Device, name: &str, source: &str) -> gpu::ShaderModule {
    let scope = d.push_error_scope(gpu::ErrorFilter::Validation);
    let module = d.create_shader_module(gpu::ShaderModuleDescriptor {
        label: Some(name),
        source: gpu::ShaderSource::Wgsl(source.into()),
    });
    if let Some(e) = pollster::block_on(scope.pop()) {
        for m in pollster::block_on(module.get_compilation_info()).messages {
            eprintln!("{} {:?}", m.message, m.location);
        }
        panic!("Cannot compile {name}: {e}");
    }
    module
}

impl Fluid {
    pub(super) fn new(
        d: &gpu::Device,
        drops: u32,
        actor: usize,
        costume: (&[SkinVertex], &[u16], &[Part]),
        frames: [&gpu::Buffer; 2],
    ) -> Self {
        let (vertices, indices, parts) = costume;
        let (targets, volume) = places(vertices, indices, parts, drops);
        let spacing = (volume / drops as f32).cbrt();
        let mut kept = Vec::new();
        let mut offset = 0;
        for p in parts {
            let end = offset + p.indices;
            // Strands are strips with a ragged edge. Her drops make better hair.
            if !matches!(p.kind.as_str(), "hair" | "brow" | "lash" | "shoe") {
                kept.extend_from_slice(&indices[offset..end]);
            }
            offset = end;
        }
        let lod_kept = if kept.is_empty() {
            Vec::new()
        } else {
            let spec = reflections::SkinLodSpec {
                skin_step: 0.024,
                cloth_step: 0.024,
                uv_bins: 1.,
                hair_keep: 0.,
                keep_eyes: false,
                keep_brows: false,
            };
            let (lod, _) = reflections::simplify_skin(
                vertices,
                &kept,
                &[(0..kept.len() as u32, reflections::SkinKind::Cloth)],
                spec,
            );
            if lod.is_empty() { kept.clone() } else { lod }
        };
        let mut joint_sums = [(Vec3::ZERO, 0u32); PALETTE];
        for v in vertices {
            let j = usize::from(v.joints[0]).min(PALETTE - 1);
            joint_sums[j].0 += Vec3::from(v.pos);
            joint_sums[j].1 += 1;
        }
        let mut joint_spheres = [(Vec3::ZERO, -1.0_f32); PALETTE];
        for (j, &(sum, n)) in joint_sums.iter().enumerate() {
            if n > 0 {
                joint_spheres[j] = (sum / n as f32, 0.0);
            }
        }
        for v in vertices {
            let j = usize::from(v.joints[0]).min(PALETTE - 1);
            if joint_spheres[j].1 >= 0.0 {
                let d = Vec3::from(v.pos).distance(joint_spheres[j].0);
                joint_spheres[j].1 = joint_spheres[j].1.max(d);
            }
        }
        let (sum, n) = vertices
            .iter()
            .filter(|v| v.joints[0] == 26)
            .fold((Vec3::ZERO, 0), |(sum, n), v| {
                (sum + Vec3::from(v.pos), n + 1)
            });
        let head = sum / n.max(1) as f32;
        let surface: Vec<Target> = vertices.iter().map(|v| target(v, depth("", v))).collect();
        let points = (vertices.len() as u32).max(GLOBES as u32 * GLOBE_POINTS);
        let rw = Use::STORAGE;
        let n = u64::from(drops);
        let b = Buffers {
            sim: storage(d, "Water rules", Use::UNIFORM, size_of::<Sim>() as u64),
            pos: storage(d, "Drops", rw, n * 16),
            vel: storage(d, "Drop velocities", rw, n * 16),
            affine: storage(d, "Drop gradients", rw, n * 48),
            density: storage(d, "Drop densities", rw, n * 4),
            aims: storage(d, "Drop aims", rw, n * 32),
            targets: init(d, "Places in her", rw, cast_slice(&targets)),
            bones: storage(d, "Her pose", rw, (2 * PALETTE * size_of::<Mat4>()) as u64),
            claims: storage(d, "Water blocks", rw, CLAIMS * 4),
            blocks: storage(d, "Wet blocks", rw, BLOCKS * 4),
            plan: storage(d, "Wet block count", rw | Use::INDIRECT, 16),
            fresh: init(d, "No blocks", Use::COPY_SRC, cast_slice(&[0u32, 1, 1, 0])),
            cells: storage(d, "Water grid", rw, BLOCKS * 64 * 16),
            puddle: storage(d, "Puddles", rw, u64::from(PUDDLE * PUDDLE) * 4),
            pools: std::array::from_fn(|_| {
                storage(d, "Wet floor", rw, u64::from(PUDDLE * PUDDLE) * 16)
            }),
            filled: storage(d, "Filled skin", rw, u64::from(points) * 4),
            surface: init(d, "Her skin", rw, cast_slice(&surface)),
            subs: (0..SUBSTEPS)
                .map(|_| storage(d, "Substep", Use::UNIFORM, 16))
                .collect(),
        };
        let shader = module(
            d,
            "Water",
            concat!(include_str!("globe.wgsl"), "\n", include_str!("fluid.wgsl")),
        );
        let build = |name: &str, bound: &[(u32, &gpu::Buffer)]| Group::new(d, &shader, name, bound);
        let mark = build(
            "mark",
            &[
                (0, &b.sim),
                (21, &b.pos),
                (22, &b.vel),
                (24, &b.aims),
                (7, &b.claims),
                (8, &b.blocks),
                (9, &b.plan),
            ],
        );
        let aim = build(
            "aim",
            &[
                (0, &b.sim),
                (1, &b.pos),
                (2, &b.vel),
                (3, &b.affine),
                (4, &b.aims),
                (5, &b.targets),
                (6, &b.bones),
                (11, &b.puddle),
            ],
        );
        let wipe = build("wipe", &[(10, &b.cells)]);
        let scatter = build(
            "scatter",
            &[
                (0, &b.sim),
                (21, &b.pos),
                (22, &b.vel),
                (23, &b.affine),
                (35, &b.density),
                (27, &b.claims),
                (10, &b.cells),
            ],
        );
        let settle = build("settle", &[(0, &b.sim), (28, &b.blocks), (10, &b.cells)]);
        let gather = b
            .subs
            .iter()
            .map(|sub| {
                build(
                    "gather",
                    &[
                        (0, &b.sim),
                        (13, sub),
                        (1, &b.pos),
                        (2, &b.vel),
                        (3, &b.affine),
                        (15, &b.density),
                        (24, &b.aims),
                        (27, &b.claims),
                        (30, &b.cells),
                    ],
                )
            })
            .collect();
        let fill = build(
            "fill",
            &[
                (0, &b.sim),
                (14, &b.surface),
                (6, &b.bones),
                (27, &b.claims),
                (30, &b.cells),
                (12, &b.filled),
            ],
        );
        let soak = [0, 1].map(|i| {
            build(
                "soak",
                &[
                    (0, &b.sim),
                    (11, &b.puddle),
                    (36, &b.pools[i]),
                    (16, &b.pools[1 - i]),
                ],
            )
        });
        let look = storage(d, "Water's look", Use::UNIFORM, size_of::<Look>() as u64);
        let draw = Draw::new(d, frames, &look, &b, drops);
        Self {
            drops,
            scene: u32::MAX,
            run: 0,
            tick: 0,
            posed: false,
            figure: Figure {
                actor,
                indices: init(d, "Water figure", Use::INDEX, cast_slice(&kept)),
                lod_indices: init(d, "Water figure LOD", Use::INDEX, cast_slice(&lod_kept)),
                vertices: init(d, "Water figure", Use::VERTEX, cast_slice(vertices)),
                count: kept.len() as u32,
                lod_count: lod_kept.len() as u32,
                points,
                spacing,
                floats: false,
                held: false,
                head,
                joint_spheres,
            },
            b,
            mark,
            aim,
            wipe,
            scatter,
            settle,
            gather,
            fill,
            soak,
            palette: [[Mat4::IDENTITY; PALETTE]; 2],
            sim_bones: [Mat4::IDENTITY; PALETTE],
            sim_lag: 0,
            calm: false,
            touched: false,
            bounds: None,
            site: Vec3::ZERO,
            wet: 0,
            look,
            draw,
        }
    }

    #[cfg(test)]
    pub(super) fn actor(&self) -> usize {
        self.figure.actor
    }

    pub(super) fn fits(&self, scene: u32, l: &Liquid, drops: u32) -> bool {
        fits_spec(
            (self.scene, self.run),
            (scene, l.run),
            l,
            self.figure.actor,
            self.drops,
            drops,
        )
    }

    /// Catch up with the dream. A live view gives up after a few ticks rather
    /// than fall further behind. A still replays everything it remembers.
    /// Returns true when the solver started over for a new scene or run.
    pub(super) fn advance(
        &mut self,
        d: &gpu::Device,
        q: &gpu::Queue,
        wardrobe: &Wardrobe,
        scene: u32,
        l: &Liquid,
        live: bool,
    ) -> bool {
        let reset = (self.scene, self.run) != (scene, l.run);
        if reset {
            self.scene = scene;
            self.run = l.run;
            self.tick = replay_start(l, live);
            self.posed = false;
            self.sim_bones = [Mat4::IDENTITY; PALETTE];
            self.sim_lag = 0;
            self.calm = false;
            self.touched = false;
            self.bounds = None;
            self.figure.floats = false;
            self.wet = 0;
            self.site = l.site;
            let mut cmd = d.create_command_encoder(&Default::default());
            let [a, b] = &self.b.pools;
            let b = [
                &self.b.pos,
                &self.b.vel,
                &self.b.density,
                &self.b.filled,
                a,
                b,
            ];
            for b in b {
                cmd.clear_buffer(b, 0, None);
            }
            q.submit([cmd.finish()]);
        }
        let mut done = 0;
        while self.tick < l.tick {
            self.tick += 1;
            if live && !reset && done == 3 {
                self.tick = l.tick;
            }
            let Some(beat) = l.beat(self.tick) else {
                continue;
            };
            done += 1;
            self.figure.held = beat.form != Form::Loose;
            let floats = match beat.form {
                Form::Loose => self.figure.floats,
                form => form == Form::Lifted,
            };
            if floats != self.figure.floats {
                self.figure.floats = floats;
                let mut cmd = d.create_command_encoder(&Default::default());
                cmd.clear_buffer(&self.b.filled, 0, None);
                q.submit([cmd.finish()]);
            }
            let prior = l.beat(self.tick - 1).filter(|_| self.tick > 1);
            if let Form::Figure(who) = beat.form {
                let down = Mat4::from_translation(-l.site);
                let bones = wardrobe
                    .sample(who, &beat.motion, beat.time, beat.show)
                    .bones
                    .map(|m| down * m);
                self.palette[0] = if self.posed { self.palette[1] } else { bones };
                if !self.posed {
                    self.sim_bones = bones;
                }
                self.palette[1] = bones;
                self.posed = true;
            }
            let age = self.tick as f32 * DT;
            let fig_pos = beat.motion.pos - l.site.xz();
            let fig_speed = prior.map_or(0., |b| (beat.motion.pos - b.motion.pos).length() / DT);
            let mut touched = false;
            let mut capsules_list = [Capsule::zeroed(); 16];
            let mut capsules = 0;
            let mut push = |c: Capsule| {
                capsules_list[capsules] = c;
                capsules += 1;
            };
            for p in beat.bodies {
                if p.w <= 0. || p.truncate().length() > 7. {
                    continue;
                }
                // The nearest body in the last beat was the same person.
                let was = prior
                    .and_then(|b| {
                        b.bodies
                            .iter()
                            .filter(|q| q.w > 0.)
                            .min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)))
                    })
                    .map_or(p, |q| *q);
                let v = ((p - was) / DT).truncate().clamp_length_max(4.);
                let foot = p.truncate();
                let dist = (foot.xz() - fig_pos).length();
                if dist < 0.90 && (v.length() > 0.15 || dist < 0.55) {
                    touched = true;
                }
                push(Capsule {
                    a: (foot + Vec3::Y * 0.12).extend(0.19),
                    b: (foot + Vec3::Y * (1.52 * p.w).max(0.2)).extend(0.),
                    v: v.extend(0.),
                });
            }
            for i in 0..2 {
                let p = beat.hands[i];
                let v = prior.map_or(Vec3::ZERO, |b| (p - b.hands[i]) / DT);
                if (p.xz() - fig_pos).length() < 0.90 && p.y < 2.2 {
                    touched = true;
                }
                push(Capsule {
                    a: p.extend(0.085),
                    b: (p + Vec3::Y * 0.01).extend(0.),
                    v: v.clamp_length_max(6.).extend(0.),
                });
            }
            let max_span = l
                .springs
                .iter()
                .map(|s| 0.95 + 0.16 * s.xz().length())
                .fold(0.95_f32, f32::max);
            let settled_age = 2.85 + max_span + 0.6;
            let calm = matches!(beat.form, Form::Figure(_))
                && beat.since >= GATHERED + 0.5
                && age >= settled_age
                && !touched
                && fig_speed < 0.25;
            self.touched = touched;
            let stride = self.sim_lag + 1;
            // While she simply stands undisturbed, sleep the sparse MPM grid for
            // three of every four ticks and step at 15 Hz with 2 substeps. Any
            // forming, motion, touch or collapse immediately wakes full rate.
            if calm && self.calm && stride < 4 && (live || self.tick < l.tick) {
                self.sim_lag = stride;
                continue;
            }
            if matches!(beat.form, Form::Figure(_)) {
                q.write_buffer(
                    &self.b.bones,
                    0,
                    cast_slice(&[self.sim_bones, self.palette[1]]),
                );
                self.sim_bones = self.palette[1];
            }
            self.sim_lag = 0;
            self.calm = calm;
            let step_dt = DT * stride as f32;
            let n: u32 = match beat.form {
                Form::Loose if beat.since < 2.6 => 6,
                Form::Loose if beat.since < 6. => 4,
                Form::Figure(_) if calm => 2,
                Form::Figure(_) if age < 7. => 4,
                _ => 3,
            };
            let dt = step_dt / n as f32;
            // Two and a bit drops along each cell edge.
            let dx = self.figure.spacing * 2.1;
            let speed = (0.62 * dx / dt).min(14.);
            let mut sim = Sim::zeroed();
            sim.step = [dt, dx, 1. / dx, step_dt];
            sim.water = [
                (dx / self.figure.spacing).powi(3),
                speed * speed,
                0.0015,
                0.25,
            ];
            sim.form = [
                match beat.form {
                    Form::Loose => 0.,
                    Form::Figure(_) => 1.,
                    Form::Lifted => 2.,
                },
                beat.since,
                age,
                9.81 * beat.gravity,
            ];
            let tension = match beat.form {
                Form::Loose => 5.,
                Form::Figure(_) => 0.,
                Form::Lifted => 26.,
            };
            sim.look = [self.figure.spacing, tension, 85., SOAKS];
            sim.lift = self.globes(age);
            for (slot, s) in sim.source.iter_mut().zip(&l.springs) {
                *slot = *s;
            }
            sim.capsules = capsules_list;
            for (slot, (lo, hi)) in sim.slabs.iter_mut().zip(&l.slabs) {
                *slot = [lo.extend(0.), hi.extend(0.)];
            }
            let cell = 0.02_f32;
            sim.lamp = l.lamp.extend(self.figure.spacing.powi(3) / (cell * cell));
            if matches!(beat.form, Form::Figure(_)) {
                let spread = 1. - (-(beat.since - 3.).max(0.) * 0.22).exp();
                let p = beat.motion.pos - l.site.xz();
                sim.feet = Vec4::new(p.x, p.y, 0.42 + 0.80 * spread, 0.0011 * spread.min(0.8));
            }
            sim.count = [
                self.drops,
                capsules as u32,
                l.slabs.len() as u32,
                l.springs.len() as u32,
            ];
            q.write_buffer(&self.b.sim, 0, bytes_of(&sim));
            for (k, sub) in self.b.subs[..n as usize].iter().enumerate() {
                let left = 1. - (k + 1) as f32 / n as f32;
                q.write_buffer(sub, 0, cast_slice(&[k as f32, left, 0., 0.]));
            }
            let mut cmd = d.create_command_encoder(&gpu::CommandEncoderDescriptor {
                label: Some("Water"),
            });
            cmd.clear_buffer(&self.b.claims, 0, None);
            cmd.copy_buffer_to_buffer(&self.b.fresh, 0, &self.b.plan, 0, 16);
            {
                let mut r = cmd.begin_compute_pass(&Default::default());
                let groups = self.drops.div_ceil(64);
                self.aim.run(&mut r, groups);
                self.mark.run(&mut r, groups);
                for k in 0..n as usize {
                    self.wipe.run_blocks(&mut r, &self.b.plan);
                    self.scatter.run(&mut r, groups);
                    self.settle.run_blocks(&mut r, &self.b.plan);
                    self.gather[k].run(&mut r, groups);
                }
                self.fill.run(&mut r, self.figure.points.div_ceil(64));
                let soak = &self.soak[self.wet];
                r.set_pipeline(&soak.pipeline);
                r.set_bind_group(0, &soak.bind, &[]);
                r.dispatch_workgroups(PUDDLE / 8, PUDDLE / 8, 1);
            }
            q.submit([cmd.finish()]);
            self.wet = 1 - self.wet;
        }
        reset
    }

    /// Where to photograph the room from. Level with her heart.
    pub(super) fn middle(&self) -> Vec3 {
        self.site + Vec3::Y * 1.3
    }

    fn globes(&self, age: f32) -> [Vec4; GLOBES] {
        let volume = self.figure.spacing.powi(3) * self.drops as f32;
        std::array::from_fn(|i| {
            let share = [0.36, 0.24, 0.18, 0.13, 0.09][i];
            let i = i as f32;
            let a = i * 2.399 + age * 0.09;
            let far = 0.28 + 0.27 * i;
            let y = 2.08 + 0.36 * (i * 1.9).sin() + 0.06 * (age * 0.8 + i).sin();
            vec3(far * a.cos(), y, far * a.sin()).extend((share * volume / 4.19).cbrt())
        })
    }

    /// Her pose, once enough of her has gathered to stand in the light.
    pub(super) fn stands(&self, l: &Liquid) -> Option<[Mat4; PALETTE]> {
        let now = l.beat(l.tick)?;
        let whole = matches!(now.form, Form::Figure(_)) && now.since > GATHERED * 0.7;
        let up = Mat4::from_translation(l.site);
        whole.then(|| self.palette[1].map(|m| up * m))
    }

    /// Match the picture, which shows people between their last two steps.
    pub(super) fn focus(&mut self, d: &gpu::Device, q: &gpu::Queue, l: &Liquid, fraction: f32) {
        let up = Mat4::from_translation(l.site);
        let bones: [Mat4; PALETTE] = std::array::from_fn(|i| {
            let (a, b) = (self.palette[0][i], self.palette[1][i]);
            up * (a * (1. - fraction) + b * fraction)
        });
        q.write_buffer(&self.draw.pose, 0, cast_slice(&bones));
        let now = l.beat(l.tick);
        let (held, soft) = match now.map(|b| b.form) {
            Some(Form::Figure(_)) => (1., 2.8),
            Some(Form::Lifted) => (1., 6.),
            _ => (0., 3.2),
        };
        let clock = (l.tick as f32 - 1. + fraction) * DT;
        let mut lift = [Vec4::ZERO; GLOBES];
        let mut head = bones[26].transform_point3(self.figure.head);
        if self.figure.floats {
            // For the moment before it bursts a globe falls like its drops.
            let fell = now.filter(|b| b.form == Form::Loose);
            let drop = fell.map_or(0., |b| 4.9 * b.gravity * b.since * b.since);
            lift = self
                .globes(clock)
                .map(|g| g + (l.site - Vec3::Y * drop).extend(0.));
            head = Vec3::INFINITY;
        }
        let max_span = l
            .springs
            .iter()
            .map(|s| 0.95 + 0.16 * s.xz().length())
            .fold(0.95_f32, f32::max);
        let settled_age = 2.85 + max_span + 0.6;
        self.bounds = match now {
            Some(b)
                if matches!(b.form, Form::Figure(_))
                    && b.since >= GATHERED + 0.5
                    && clock >= settled_age
                    && !self.touched =>
            {
                let mut lo = Vec3::INFINITY;
                let mut hi = Vec3::NEG_INFINITY;
                for (m, &(center, radius)) in bones.iter().zip(&self.figure.joint_spheres) {
                    if radius >= 0. {
                        let p = m.transform_point3(center);
                        let r = Vec3::splat(radius);
                        lo = lo.min(p - r);
                        hi = hi.max(p + r);
                    }
                }
                if lo.cmple(hi).all() {
                    lo = vec3(lo.x - 0.35, (l.site.y - 0.05).min(lo.y - 0.10), lo.z - 0.35);
                    hi = vec3(hi.x + 0.35, hi.y + 0.25, hi.z + 0.35);
                    Some((lo, hi))
                } else {
                    None
                }
            }
            Some(b)
                if self.figure.floats
                    && b.form == Form::Lifted
                    && b.since >= 2.5
                    && clock >= settled_age =>
            {
                let mut lo = Vec3::INFINITY;
                let mut hi = Vec3::NEG_INFINITY;
                for g in lift {
                    if g.w > 0. {
                        let r = Vec3::splat(g.w * 2.8);
                        lo = lo.min(g.truncate() - r);
                        hi = hi.max(g.truncate() + r);
                    }
                }
                lo.cmple(hi).all().then_some((lo, hi))
            }
            _ => None,
        };
        let trail = if self.sim_lag > 0 {
            0.
        } else {
            (1. - fraction) * DT
        };
        q.write_buffer(
            &self.look,
            0,
            bytes_of(&Look {
                origin: l.site.extend(self.figure.spacing),
                clock: [trail, clock, held, self.drops as f32],
                head: head.extend(soft),
                lift,
                flames: std::array::from_fn(|i| l.flames.get(i).copied().unwrap_or(Vec4::ZERO)),
            }),
        );
        let mut cmd = d.create_command_encoder(&gpu::CommandEncoderDescriptor {
            label: Some("Drops that show"),
        });
        cmd.copy_buffer_to_buffer(&self.draw.none, 0, &self.draw.tally, 0, 16);
        self.draw.pick.run(
            &mut cmd.begin_compute_pass(&Default::default()),
            self.drops.div_ceil(64),
        );
        q.submit([cmd.finish()]);
    }

    pub(super) fn fit(&mut self, d: &gpu::Device, p: &pipeline::Pipelines, seen: Seen) {
        self.draw.fit(d, p, seen);
    }

    /// Stand upside down in the polished floor, before the floor is shaded.
    pub(super) fn reflect(
        &self,
        cmd: &mut gpu::CommandEncoder,
        view: &Frame,
        floor: &gpu::TextureView,
        depth: &gpu::TextureView,
        window: Option<[u32; 4]>,
        times: &mut super::gpu_profile::Passes,
    ) {
        let size = floor.texture().size();
        let Some(mut cut) = project_bounds(view, self.bounds, (size.width, size.height), 8) else {
            return;
        };
        if let Some(w) = window {
            let x0 = cut[0].max(w[0]);
            let y0 = cut[1].max(w[1]);
            let x1 = (cut[0] + cut[2]).min(w[0] + w[2]);
            let y1 = (cut[1] + cut[3]).min(w[1] + w[3]);
            if x1 <= x0 || y1 <= y0 {
                return;
            }
            cut = [x0, y0, x1 - x0, y1 - y0];
        }
        let load = gpu::LoadOp::Load;
        let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
            label: Some("Water in the floor"),
            timestamp_writes: times.render("water_below"),
            color_attachments: &[Some(gpu::RenderPassColorAttachment {
                view: floor,
                resolve_target: None,
                depth_slice: None,
                ops: gpu::Operations {
                    load,
                    store: gpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(gpu::Operations {
                    load: gpu::LoadOp::Load,
                    store: gpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        r.set_scissor_rect(cut[0], cut[1], cut[2], cut[3]);
        let s = self.draw.screen.as_ref().unwrap();
        r.set_bind_group(0, &self.draw.below, &[]);
        r.set_bind_group(1, &s.only_z, &[]);
        // Beads that run down her are too fine for the floor to show.
        let drops = !self.figure.held;
        self.draw
            .bodies(&mut r, &self.draw.glimpse, &self.figure, drops, true);
    }

    /// Draw over the finished room.
    pub(super) fn draw(
        &self,
        cmd: &mut gpu::CommandEncoder,
        p: &pipeline::Pipelines,
        view: &Frame,
        target: (&gpu::TextureView, &gpu::TextureView),
        times: &mut super::gpu_profile::Passes,
    ) {
        self.draw.paint(
            cmd,
            p,
            (view, self.bounds),
            target,
            (&self.figure, self.wet),
            times,
        );
    }
}

/// Project a world AABB to an inclusive pixel scissor rect `[x, y, w, h]`,
/// padded by `pad` pixels. Returns `None` when completely off-screen, or
/// `Some(full)` when any corner crosses or sits behind the near plane.
fn project_bounds(
    view: &Frame,
    bounds: Option<(Vec3, Vec3)>,
    size: (u32, u32),
    pad: u32,
) -> Option<[u32; 4]> {
    let full = [0, 0, size.0, size.1];
    let Some((lo, hi)) = bounds else {
        return Some(full);
    };
    if view.bend[2] != 0. || view.fabric[2] != 0. {
        return Some(full);
    }
    let mut min_uv = Vec2::INFINITY;
    let mut max_uv = Vec2::NEG_INFINITY;
    for i in 0..8 {
        let p = vec3(
            if i & 1 != 0 { hi.x } else { lo.x },
            if i & 2 != 0 { hi.y } else { lo.y },
            if i & 4 != 0 { hi.z } else { lo.z },
        );
        let c = view.vp * p.extend(1.);
        if !c.is_finite() || c.w <= 0.15 {
            return Some(full);
        }
        let uv = vec2(c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5);
        min_uv = min_uv.min(uv);
        max_uv = max_uv.max(uv);
    }
    if max_uv.x <= 0. || max_uv.y <= 0. || min_uv.x >= 1. || min_uv.y >= 1. {
        return None;
    }
    let w = size.0 as f32;
    let h = size.1 as f32;
    let p = pad as f32;
    let x0 = ((min_uv.x * w).floor() - p).clamp(0., w) as u32;
    let y0 = ((min_uv.y * h).floor() - p).clamp(0., h) as u32;
    let x1 = ((max_uv.x * w).ceil() + p).clamp(0., w) as u32;
    let y1 = ((max_uv.y * h).ceil() + p).clamp(0., h) as u32;
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1 - x0, y1 - y0])
}

fn scale_rect([x, y, w, h]: [u32; 4], div: u32, full: (u32, u32)) -> [u32; 4] {
    let tw = (full.0 / div).max(1);
    let th = (full.1 / div).max(1);
    let x0 = (x / div).min(tw.saturating_sub(1));
    let y0 = (y / div).min(th.saturating_sub(1));
    let x1 = (x + w).div_ceil(div).clamp(x0 + 1, tw);
    let y1 = (y + h).div_ceil(div).clamp(y0 + 1, th);
    [x0, y0, x1 - x0, y1 - y0]
}

/// The finished picture, its depth, the room in every direction and the
/// reflection in the floor.
type Seen<'a> = (
    &'a gpu::TextureView,
    &'a gpu::TextureView,
    &'a gpu::TextureView,
    &'a gpu::TextureView,
);

struct Screen {
    size: (u32, u32),
    source: [gpu::TextureView; 3],
    floor: gpu::BindGroup,
    behind: gpu::BindGroup,
    blurred: Mips,
    scene: gpu::TextureView,
    scene_z: gpu::TextureView,
    raw: gpu::TextureView,
    skin: gpu::TextureView,
    zbuffer: gpu::TextureView,
    spare: [gpu::TextureView; 2],
    level: [gpu::BindGroup; 2],
    level_first: gpu::BindGroup,
    level_input: gpu::BindGroup,
    far: gpu::TextureView,
    far_buffer: gpu::TextureView,
    body: gpu::TextureView,
    far_spare: gpu::TextureView,
    far_level: [gpu::BindGroup; 2],
    far_input: gpu::BindGroup,
    only_z: gpu::BindGroup,
    water: gpu::BindGroup,
    film: gpu::TextureView,
    laid: gpu::BindGroup,
}

enum Blend {
    None,
    Add,
    /// Add the colour to what was there, scaled by alpha.
    Over,
}

struct Draw {
    pose: gpu::Buffer,
    pick: Group,
    /// The indirect draw of the drops that show, and an empty one.
    tally: gpu::Buffer,
    none: gpu::Buffer,
    world: [gpu::BindGroup; 2],
    /// The same as the floor's own camera sees it.
    below: gpu::BindGroup,
    glimpse: [gpu::RenderPipeline; 3],
    maps: gpu::BindGroupLayout,
    one: gpu::BindGroupLayout,
    room: gpu::BindGroupLayout,
    ground: gpu::RenderPipeline,
    sampler: gpu::Sampler,
    blank: gpu::TextureView,
    behind: gpu::RenderPipeline,
    /// Her skin, the globes and the drops, first their near side and then their
    /// far one.
    faces: [[gpu::RenderPipeline; 3]; 2],
    body: gpu::RenderPipeline,
    level: [gpu::RenderPipeline; 3],
    water: gpu::RenderPipeline,
    lay: gpu::RenderPipeline,
    screen: Option<Screen>,
}

impl Draw {
    fn new(
        d: &gpu::Device,
        [frame, below]: [&gpu::Buffer; 2],
        look: &gpu::Buffer,
        b: &Buffers,
        drops: u32,
    ) -> Self {
        use gpu::ShaderStages as At;
        let shader = module(
            d,
            "Water surface",
            concat!(
                include_str!("frame.wgsl"),
                "\n",
                include_str!("globe.wgsl"),
                "\n",
                include_str!("liquid.wgsl")
            ),
        );
        let entry = |binding, visibility, ty| gpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let uniform = gpu::BindingType::Buffer {
            ty: gpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let read = gpu::BindingType::Buffer {
            ty: gpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let texture = |filterable| gpu::BindingType::Texture {
            sample_type: gpu::TextureSampleType::Float { filterable },
            view_dimension: gpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = |label, entries: &[_]| {
            d.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let mut world = vec![
            entry(0, At::VERTEX_FRAGMENT, uniform),
            entry(1, At::VERTEX_FRAGMENT, uniform),
        ];
        world.extend([2, 6, 7].map(|i| entry(i, At::VERTEX, read)));
        world.push(entry(9, At::FRAGMENT, read));
        let world_layout = layout("Water in the world", &world);
        let maps = layout(
            "Water faces",
            &[
                entry(0, At::FRAGMENT, texture(true)),
                entry(1, At::FRAGMENT, texture(false)),
                entry(2, At::FRAGMENT, texture(false)),
                entry(3, At::FRAGMENT, texture(true)),
                entry(4, At::FRAGMENT, texture(false)),
                entry(5, At::FRAGMENT, texture(true)),
                entry(
                    6,
                    At::FRAGMENT,
                    gpu::BindingType::Sampler(gpu::SamplerBindingType::Filtering),
                ),
                entry(7, At::FRAGMENT, texture(true)),
            ],
        );
        let one = layout("Rough water", &[entry(0, At::FRAGMENT, texture(false))]);
        let room = layout(
            "Finished room",
            &[
                entry(0, At::FRAGMENT, texture(true)),
                entry(
                    1,
                    At::FRAGMENT,
                    gpu::BindingType::Texture {
                        sample_type: gpu::TextureSampleType::Depth,
                        view_dimension: gpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        );
        let pose = storage(d, "Drawn pose", Use::STORAGE, (PALETTE * 64) as u64);
        let shown = storage(d, "Drops that show", Use::STORAGE, u64::from(drops) * 48);
        let bind = |frame, pool| {
            let bound = [
                (0, frame),
                (1, look),
                (2, &shown),
                (6, &pose),
                (7, &b.filled),
                (9, pool),
            ];
            group(d, "Water in the world", &world_layout, &bound)
        };
        let tally = storage(d, "How many show", Use::STORAGE | Use::INDIRECT, 16);
        let pick = Group::new(
            d,
            &shader,
            "pick",
            &[
                (1, look),
                (7, &b.filled),
                (10, &b.pos),
                (11, &b.vel),
                (12, &b.affine),
                (13, &b.density),
                (14, &b.aims),
                (15, &shown),
                (16, &tally),
            ],
        );
        let world = b.pools.each_ref().map(|pool| bind(frame, pool));
        let below = bind(below, &b.pools[0]);
        let person = [Some(gpu::VertexBufferLayout {
            array_stride: size_of::<SkinVertex>() as u64,
            step_mode: gpu::VertexStepMode::Vertex,
            attributes: &gpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2,3=>Float32x4,4=>Uint8x4],
        })];
        let build = |vs: &str,
                     fs: &str,
                     groups: &[Option<&gpu::BindGroupLayout>],
                     targets: &[gpu::TextureFormat],
                     depth: Option<gpu::CompareFunction>,
                     blend: Blend| {
            let layout = d.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
                label: Some(fs),
                bind_group_layouts: groups,
                immediate_size: 0,
            });
            let one = gpu::BlendComponent {
                src_factor: gpu::BlendFactor::One,
                dst_factor: gpu::BlendFactor::One,
                operation: gpu::BlendOperation::Add,
            };
            let targets: Vec<_> = targets
                .iter()
                .map(|&format| {
                    Some(gpu::ColorTargetState {
                        format,
                        blend: match blend {
                            Blend::None => None,
                            Blend::Add => Some(gpu::BlendState {
                                color: one,
                                alpha: one,
                            }),
                            Blend::Over => Some(gpu::BlendState {
                                color: gpu::BlendComponent {
                                    dst_factor: gpu::BlendFactor::SrcAlpha,
                                    ..one
                                },
                                alpha: gpu::BlendComponent {
                                    src_factor: gpu::BlendFactor::Zero,
                                    ..one
                                },
                            }),
                        },
                        write_mask: gpu::ColorWrites::ALL,
                    })
                })
                .collect();
            d.create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&layout),
                vertex: gpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    buffers: if vs == "figure" { &person } else { &[] },
                    compilation_options: Default::default(),
                },
                primitive: Default::default(),
                depth_stencil: depth.map(|compare| gpu::DepthStencilState {
                    format: pipeline::DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(gpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    targets: &targets,
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use Blend::{Add, None as Opaque};
        use gpu::CompareFunction::{Always, Greater, Less, LessEqual};
        let hdr = pipeline::HDR;
        let w = Some(&world_layout);
        let m = Some(&maps);
        let sampler = d.create_sampler(&gpu::SamplerDescriptor {
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            mipmap_filter: gpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let blank =
            super::target(d, 1, 1, hdr, Tex::TEXTURE_BINDING).create_view(&Default::default());
        Self {
            behind: build(
                "whole",
                "behind",
                &[w, m, Some(&room)],
                &[hdr, ZSURFACE],
                None,
                Opaque,
            ),
            faces: [
                [
                    build(
                        "figure",
                        "figureFront",
                        &[w, m],
                        &[ZSURFACE, hdr],
                        Some(Less),
                        Opaque,
                    ),
                    build(
                        "globe",
                        "figureFront",
                        &[w, m],
                        &[ZSURFACE, hdr],
                        Some(Less),
                        Opaque,
                    ),
                    build(
                        "drop",
                        "dropFront",
                        &[w, m],
                        &[ZSURFACE, hdr],
                        Some(Less),
                        Opaque,
                    ),
                ],
                [
                    build(
                        "figure",
                        "figureBack",
                        &[w, m],
                        &[ZSURFACE],
                        Some(Greater),
                        Opaque,
                    ),
                    build(
                        "globe",
                        "figureBack",
                        &[w, m],
                        &[ZSURFACE],
                        Some(Greater),
                        Opaque,
                    ),
                    build(
                        "drop",
                        "dropBack",
                        &[w, m],
                        &[ZSURFACE],
                        Some(Greater),
                        Opaque,
                    ),
                ],
            ],
            body: build("dropBodyVert", "dropBody", &[w, m], &[hdr], None, Add),
            level: [
                build(
                    "whole",
                    "across",
                    &[w, m, Some(&one)],
                    &[ZSURFACE],
                    None,
                    Opaque,
                ),
                build(
                    "whole",
                    "down",
                    &[w, m, Some(&one)],
                    &[ZSURFACE],
                    None,
                    Opaque,
                ),
                build(
                    "whole",
                    "tidy",
                    &[w, m, Some(&one)],
                    &[ZSURFACE],
                    None,
                    Opaque,
                ),
            ],
            water: build("whole", "water", &[w, m], &[hdr], None, Opaque),
            lay: build(
                "whole",
                "lay",
                &[w, m, Some(&one)],
                &[hdr],
                Some(Always),
                Blend::Over,
            ),
            ground: build(
                "rug",
                "ground",
                &[w, m, Some(&room)],
                &[hdr],
                None,
                Blend::Over,
            ),
            glimpse: [
                build(
                    "figure",
                    "figureGlimpse",
                    &[w, m],
                    &[hdr],
                    Some(LessEqual),
                    Opaque,
                ),
                build(
                    "globe",
                    "figureGlimpse",
                    &[w, m],
                    &[hdr],
                    Some(LessEqual),
                    Opaque,
                ),
                build(
                    "drop",
                    "dropGlimpse",
                    &[w, m],
                    &[hdr],
                    Some(LessEqual),
                    Opaque,
                ),
            ],
            pose,
            none: init(d, "None show", Use::COPY_SRC, cast_slice(&[6u32, 0, 0, 0])),
            tally,
            pick,
            world,
            below,
            maps,
            one,
            room,
            sampler,
            blank,
            screen: None,
        }
    }

    fn fit(
        &mut self,
        d: &gpu::Device,
        p: &pipeline::Pipelines,
        (hdr, depth, around, polished): Seen,
    ) {
        let source = [hdr, around, polished].map(Clone::clone);
        if self.screen.as_ref().is_some_and(|s| s.source == source) {
            return;
        }
        let size = hdr.texture().size();
        let make = |div: u32, format| {
            super::target(
                d,
                (size.width / div).max(1),
                (size.height / div).max(1),
                format,
                Tex::TEXTURE_BINDING,
            )
            .create_view(&Default::default())
        };
        let whole = d.create_texture(&gpu::TextureDescriptor {
            label: Some("Room behind the water"),
            size,
            dimension: gpu::TextureDimension::D2,
            mip_level_count: size.max_mips(gpu::TextureDimension::D2).min(6),
            sample_count: 1,
            format: pipeline::HDR,
            usage: Tex::TEXTURE_BINDING | Tex::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let (scene, blurred) = mips(d, p, &whole, &self.sampler);
        let scene_z = make(1, ZSURFACE);
        let raw = make(1, ZSURFACE);
        let skin = make(1, pipeline::HDR);
        let spare = [make(1, ZSURFACE), make(1, ZSURFACE)];
        let far = make(2, ZSURFACE);
        let far_spare = make(2, ZSURFACE);
        let body = make(4, pipeline::HDR);
        let film = make(1, pipeline::HDR);
        let maps = |scene: &_, scene_z: &_, near: &_, skin: &_, far: &_, body: &_| {
            pipeline::group(
                d,
                &self.maps,
                &[
                    super::TV(scene),
                    super::TV(scene_z),
                    super::TV(near),
                    super::TV(skin),
                    super::TV(far),
                    super::TV(body),
                    super::S(&self.sampler),
                    super::TV(around),
                ],
            )
        };
        let none = make(8, ZSURFACE);
        let blank = &self.blank;
        let one = |v: &_| pipeline::group(d, &self.one, &[super::TV(v)]);
        self.screen = Some(Screen {
            size: (size.width, size.height),
            source,
            floor: pipeline::group(d, &self.room, &[super::TV(polished), super::TV(depth)]),
            blurred,
            behind: pipeline::group(d, &self.room, &[super::TV(hdr), super::TV(depth)]),
            only_z: maps(blank, &scene_z, &none, blank, &none, blank),
            level_input: maps(blank, &none, &none, &skin, &none, blank),
            far_input: maps(blank, &none, &none, blank, &none, blank),
            far_level: [one(&far), one(&far_spare)],
            level_first: one(&raw),
            level: [one(&spare[0]), one(&spare[1])],
            water: maps(
                &whole.create_view(&Default::default()),
                &scene_z,
                &spare[1],
                &skin,
                &far,
                &body,
            ),
            laid: one(&film),
            film,
            zbuffer: make(1, pipeline::DEPTH),
            far_buffer: make(2, pipeline::DEPTH),
            scene,
            scene_z,
            raw,
            skin,
            spare,
            far,
            far_spare,
            body,
        });
    }

    fn bodies(
        &self,
        r: &mut gpu::RenderPass,
        [skin, globe, drop]: &[gpu::RenderPipeline; 3],
        figure: &Figure,
        drops: bool,
        lod: bool,
    ) {
        if figure.floats {
            r.set_pipeline(globe);
            r.draw(0..GLOBE_CORNERS, 0..GLOBES as u32);
        } else {
            r.set_pipeline(skin);
            r.set_vertex_buffer(0, figure.vertices.slice(..));
            let (indices, count) = if lod {
                (&figure.lod_indices, figure.lod_count)
            } else {
                (&figure.indices, figure.count)
            };
            r.set_index_buffer(indices.slice(..), gpu::IndexFormat::Uint16);
            r.draw_indexed(0..count, 0, 0..1);
        }
        if drops {
            r.set_pipeline(drop);
            r.draw_indirect(&self.tally, 0);
        }
    }

    fn paint(
        &self,
        cmd: &mut gpu::CommandEncoder,
        p: &pipeline::Pipelines,
        (view, bounds): (&Frame, Option<(Vec3, Vec3)>),
        (hdr, depth): (&gpu::TextureView, &gpu::TextureView),
        (figure, wet): (&Figure, usize),
        times: &mut super::gpu_profile::Passes,
    ) {
        let s = self.screen.as_ref().unwrap();
        // Nothing yet drawn is infinitely far, or for the back infinitely near.
        let to = |view, clear: Option<f64>| {
            Some(gpu::RenderPassColorAttachment {
                view,
                resolve_target: None,
                depth_slice: None,
                ops: gpu::Operations {
                    load: clear.map_or(gpu::LoadOp::Load, |v| {
                        gpu::LoadOp::Clear(gpu::Color {
                            r: v,
                            g: 0.,
                            b: 0.,
                            a: 0.,
                        })
                    }),
                    store: gpu::StoreOp::Store,
                },
            })
        };
        let z = |view, load, store| {
            Some(gpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(gpu::Operations { load, store }),
                stencil_ops: None,
            })
        };
        let world = &self.world[wet];
        {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Wet floor"),
                timestamp_writes: times.render("water_floor"),
                color_attachments: &[to(hdr, None)],
                ..Default::default()
            });
            r.set_pipeline(&self.ground);
            r.set_bind_group(0, world, &[]);
            r.set_bind_group(1, &s.only_z, &[]);
            r.set_bind_group(2, &s.floor, &[]);
            r.draw(0..6, 0..1);
        }
        let Some(rect) = project_bounds(view, bounds, s.size, 36) else {
            return;
        };
        let half_rect = scale_rect(rect, 2, s.size);
        let body_rect = scale_rect(rect, 4, s.size);
        {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Room behind the water"),
                timestamp_writes: times.render("water_room"),
                color_attachments: &[to(&s.scene, Some(0.)), to(&s.scene_z, Some(0.))],
                ..Default::default()
            });
            r.set_pipeline(&self.behind);
            r.set_bind_group(0, world, &[]);
            r.set_bind_group(1, &s.level_input, &[]);
            r.set_bind_group(2, &s.behind, &[]);
            r.draw(0..3, 0..1);
        }
        for (view, finer) in &s.blurred {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Room behind the water"),
                color_attachments: &[to(view, Some(0.))],
                ..Default::default()
            });
            r.set_pipeline(&p.downsample);
            r.set_bind_group(0, finer, &[]);
            r.draw(0..3, 0..1);
        }
        let near = [to(&s.raw, Some(1000.)), to(&s.skin, Some(0.))];
        let far = [to(&s.far, Some(1000.))];
        for (back, name, colours, buffer, start, cut) in [
            (0, "water_near", &near[..], &s.zbuffer, 1., rect),
            (1, "water_far", &far[..], &s.far_buffer, 0., half_rect),
        ] {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some(name),
                timestamp_writes: times.render(name),
                color_attachments: colours,
                depth_stencil_attachment: z(
                    buffer,
                    gpu::LoadOp::Clear(start),
                    gpu::StoreOp::Discard,
                ),
                ..Default::default()
            });
            r.set_scissor_rect(cut[0], cut[1], cut[2], cut[3]);
            r.set_bind_group(0, world, &[]);
            r.set_bind_group(1, &s.only_z, &[]);
            self.bodies(&mut r, &self.faces[back], figure, true, back == 1);
        }
        {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Body of water"),
                timestamp_writes: times.render("water_body"),
                color_attachments: &[to(&s.body, Some(0.))],
                ..Default::default()
            });
            r.set_scissor_rect(body_rect[0], body_rect[1], body_rect[2], body_rect[3]);
            r.set_bind_group(0, world, &[]);
            r.set_bind_group(1, &s.only_z, &[]);
            r.set_pipeline(&self.body);
            r.draw_indirect(&self.tally, 0);
        }
        let round = [
            (0, &s.level_input, &s.level_first, &s.spare[1], rect),
            (1, &s.level_input, &s.level[1], &s.spare[0], rect),
            (0, &s.level_input, &s.level[0], &s.spare[1], rect),
            (1, &s.level_input, &s.level[1], &s.spare[0], rect),
            (2, &s.level_input, &s.level[0], &s.spare[1], rect),
            (0, &s.far_input, &s.far_level[0], &s.far_spare, half_rect),
            (1, &s.far_input, &s.far_level[1], &s.far, half_rect),
        ];
        // A second round is for water that has no surface but its drops.
        let second = |i: &usize| figure.held && (2..4).contains(i);
        for (way, input, from, out, cut) in (0..7).filter(|i| !second(i)).map(|i| round[i]) {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Still the water"),
                timestamp_writes: times.render("water_level"),
                color_attachments: &[to(out, Some(1000.))],
                ..Default::default()
            });
            r.set_scissor_rect(cut[0], cut[1], cut[2], cut[3]);
            r.set_pipeline(&self.level[way]);
            r.set_bind_group(0, world, &[]);
            r.set_bind_group(1, input, &[]);
            r.set_bind_group(2, from, &[]);
            r.draw(0..3, 0..1);
        }
        {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Water"),
                timestamp_writes: times.render("water"),
                color_attachments: &[to(&s.film, Some(0.))],
                ..Default::default()
            });
            r.set_scissor_rect(rect[0], rect[1], rect[2], rect[3]);
            r.set_pipeline(&self.water);
            r.set_bind_group(0, world, &[]);
            r.set_bind_group(1, &s.water, &[]);
            r.draw(0..3, 0..1);
        }
        let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
            label: Some("Water over the room"),
            timestamp_writes: times.render("water_lay"),
            color_attachments: &[to(hdr, None)],
            depth_stencil_attachment: z(depth, gpu::LoadOp::Load, gpu::StoreOp::Store),
            ..Default::default()
        });
        r.set_scissor_rect(rect[0], rect[1], rect[2], rect[3]);
        r.set_pipeline(&self.lay);
        r.set_bind_group(0, world, &[]);
        r.set_bind_group(1, &s.water, &[]);
        r.set_bind_group(2, &s.laid, &[]);
        r.draw(0..3, 0..1);
    }
}

fn fits_spec(
    cur: (u32, u32),
    next: (u32, u32),
    l: &Liquid,
    actor: usize,
    cur_drops: u32,
    next_drops: u32,
) -> bool {
    let same = l.beat(l.tick).is_none_or(|b| match b.form {
        Form::Figure(who) => model_id(who) == actor,
        _ => true,
    });
    same && (cur_drops == next_drops || (cur == next && l.tick > l.beats.len() as u32))
}

/// Once early beats have been evicted (or on a live wake/figure swap), settle
/// the final half-second via `late_born` drops instead of replaying up to
/// `MEMORY` ticks on one frame.
fn replay_start(l: &Liquid, live: bool) -> u32 {
    if l.beat(1).is_none() || (live && l.tick > 30) {
        l.tick.saturating_sub(30)
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    #[test]
    fn empty_costume_places_returns_empty_without_panicking() {
        let (targets, volume) = places(&[], &[], &[], 64);
        assert!(targets.is_empty());
        assert_eq!(volume, 0.);

        let eye_only = [Part {
            kind: "eye".into(),
            indices: 3,
            albedo: String::new(),
            normal: None,
        }];
        let v = SkinVertex {
            pos: [0.; 3],
            normal: [0., 1., 0.],
            uv: [0.; 2],
            weights: [1., 0., 0., 0.],
            joints: [0; 4],
            open: [0; 4],
        };
        let (targets, volume) = places(&[v, v, v], &[0, 1, 2], &eye_only, 64);
        assert!(targets.is_empty());
        assert_eq!(volume, 0.);
    }

    fn run_liquid(rule: &str, ticks: usize) -> Game {
        let mut g = Game::new(1737324).unwrap();
        g.start();
        g.automatic = false;
        g.rule(rule, 0).unwrap();
        g.r.tension = 0;
        for _ in 0..ticks {
            g.tick();
        }
        g
    }

    #[test]
    fn fits_rebuilds_on_costume_swap_and_preserves_wrapped_live_run_across_quality_change() {
        let mut g = run_liquid("waterFigure('Mira')", 60);
        let l = g.liquid.as_ref().unwrap();
        let run = l.run;
        assert!(fits_spec(
            (0, run),
            (0, run),
            l,
            model_id(0),
            DROPS[2],
            DROPS[2]
        ));
        // Early run can rebuild cleanly at a new drop tier.
        assert!(!fits_spec(
            (0, run),
            (0, run),
            l,
            model_id(0),
            DROPS[2],
            DROPS[3]
        ));
        assert!(!fits_spec(
            (0, run + 99),
            (0, run),
            l,
            model_id(0),
            DROPS[2],
            DROPS[3]
        ));

        // Swapping to Julian on the same run must reject Mira's actor mesh.
        g.rule("waterFigure('Julian')", 0).unwrap();
        g.r.tension = 0;
        g.tick();
        let l = g.liquid.as_ref().unwrap();
        assert_eq!(l.run, run);
        assert!(!fits_spec(
            (0, run),
            (0, run),
            l,
            model_id(0),
            DROPS[2],
            DROPS[2]
        ));
        assert!(fits_spec(
            (0, run),
            (0, run),
            l,
            model_id(1),
            DROPS[2],
            DROPS[2]
        ));

        // Lifting water (defaults to Mira's actor) then shaping Julian must also rebuild.
        let mut g2 = run_liquid("liftWater()", 30);
        let run2 = g2.liquid.as_ref().unwrap().run;
        assert_ne!(run, run2);
        g2.rule("waterFigure('Julian')", 0).unwrap();
        g2.r.tension = 0;
        g2.tick();
        let l2 = g2.liquid.as_ref().unwrap();
        assert!(!fits_spec(
            (0, run2),
            (0, run2),
            l2,
            model_id(0),
            DROPS[2],
            DROPS[2]
        ));

        // Once beat memory has wrapped, a quality change keeps the active actor run alive.
        let wrapped = run_liquid("waterFigure('Mira')", 1600);
        let lw = wrapped.liquid.as_ref().unwrap();
        assert!(fits_spec(
            (0, lw.run),
            (0, lw.run),
            lw,
            model_id(0),
            DROPS[2],
            DROPS[3]
        ));
        assert!(!fits_spec(
            (1, lw.run),
            (0, lw.run),
            lw,
            model_id(0),
            DROPS[2],
            DROPS[3]
        ));
    }

    #[test]
    fn replay_start_preserves_early_stills_and_caps_wrapped_or_live_catchup() {
        let early = run_liquid("waterFigure('Mira')", 180);
        let l = early.liquid.as_ref().unwrap();
        assert_eq!(replay_start(l, false), 0);
        assert_eq!(replay_start(l, true), 150);

        let wrapped = run_liquid("waterFigure('Mira')", 1600);
        let l = wrapped.liquid.as_ref().unwrap();
        assert!(l.beat(1).is_none());
        assert_eq!(replay_start(l, false), l.tick - 30);
        assert_eq!(replay_start(l, true), l.tick - 30);
    }

    #[test]
    fn project_bounds_scissors_visible_box_and_scales_safely() {
        let mut view = Frame::zeroed();
        view.vp = Mat4::perspective_rh(60_f32.to_radians(), 16. / 9., 0.1, 100.)
            * Mat4::look_at_rh(vec3(0., 1.6, 5.), vec3(0., 1.0, 0.), Vec3::Y);
        let size = (2263, 1414);
        // Box in front of camera produces a tight scissor strictly inside the frame.
        let rect = project_bounds(
            &view,
            Some((vec3(-0.6, 0., -0.6), vec3(0.6, 1.8, 0.6))),
            size,
            36,
        )
        .unwrap();
        assert!(rect[2] > 0 && rect[3] > 0);
        assert!(rect[0] + rect[2] <= size.0 && rect[1] + rect[3] <= size.1);
        assert!(
            rect[2] < size.0 / 2,
            "expected tight horizontal scissor, got {rect:?}"
        );

        // Box behind camera returns full screen safely rather than clipping near plane.
        let near = project_bounds(
            &view,
            Some((vec3(-1., 0., 4.5), vec3(1., 2., 5.5))),
            size,
            36,
        );
        assert_eq!(near, Some([0, 0, size.0, size.1]));

        // Box far to the right outside frustum is culled completely.
        let off = project_bounds(
            &view,
            Some((vec3(40., 0., -1.), vec3(42., 2., 1.))),
            size,
            36,
        );
        assert_eq!(off, None);

        // Scaled half/quarter rects always stay within floor-divided target extents.
        for div in [2u32, 4] {
            let scaled = scale_rect(rect, div, size);
            assert!(scaled[2] > 0 && scaled[3] > 0);
            assert!(scaled[0] + scaled[2] <= size.0 / div);
            assert!(scaled[1] + scaled[3] <= size.1 / div);
        }
    }
}
