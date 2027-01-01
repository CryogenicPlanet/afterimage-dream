//! Light that knows where things are. Each half-resolution pixel sends one ray
//! to a nearby lamp and one into the room, so chairs ground themselves, sconces
//! throw soft shadows and a red carpet warms the cloth above it. Anything the
//! Architect makes is in the scene the moment it is drawn. The result is stored
//! as first-order harmonics, so that folds and pores still shape it.
//!
//! Needs `EXPERIMENTAL_RAY_QUERY` and a chip that traces in hardware. Without
//! them `Rays::new` returns None, and the baked lamp field and screen-space
//! contact light the room as before.
use super::{
    CAST, Geometry, Instances, S, Shape, TV, Tex, Use, VISITORS, gpu, init, pipeline, storage,
    target, volume,
};
use crate::{
    geometry::{Instance, Mesh, Vertex},
    stage::Lamp,
    wardrobe::{BONES, PALETTE, SkinVertex},
};
use bytemuck::{Pod, Zeroable, cast_slice};
use glam::{Mat3, Mat4, Vec3, Vec4};
use gpu::BufferBindingType as Buf;
use std::collections::BTreeMap;

const STILL: u32 = 1 << 14;
const LIVE: u32 = 1 << 12;
/// Lists of lamps fill the box of baked light, in cells four of its own wide.
const GRID: [usize; 3] = [
    volume::GRID[0] as usize / 4,
    volume::GRID[1] as usize / 4,
    volume::GRID[2] as usize / 4,
];
const CELL: f32 = 4. * volume::SPACING;
const PER_CELL: usize = 16;
/// Fixed lamps, and after them the fires that burn this moment.
const BULBS: usize = 4096;
const FLAMES: usize = 32;
const FACETS: u64 = 1 << 23;
const HELD: f32 = -7.;
/// Which rays an instance stops. `clear_way` in rays.wgsl uses the second.
pub(super) const SEEN: u8 = 1;
pub(super) const SHADES: u8 = 2;
/// À-trous passes after the temporal one, each reaching twice as far.
const PASSES: usize = 4;

fn ray_limits_supported(l: &gpu::Limits) -> bool {
    l.max_acceleration_structures_per_shader_stage >= 2
        && l.max_blas_primitive_count > 0
        && l.max_blas_geometry_count > 0
        && l.max_tlas_instance_count > 0
}
/// Metal answers ray queries on every Apple chip, but before the M3 it does so
/// in software. On an M1 Pro that takes 50 ms a frame.
fn in_hardware(chip: &str) -> bool {
    !matches!(chip.split(' ').nth(1), Some("M1" | "M2"))
}
pub(super) fn features(adapter: &gpu::Adapter) -> gpu::Features {
    if in_hardware(&adapter.get_info().name)
        && adapter
            .features()
            .contains(gpu::Features::EXPERIMENTAL_RAY_QUERY)
        && ray_limits_supported(&adapter.limits())
    {
        gpu::Features::EXPERIMENTAL_RAY_QUERY
    } else {
        gpu::Features::empty()
    }
}
pub(super) fn limits(adapter: &gpu::Adapter) -> gpu::Limits {
    let mut limits = gpu::Limits::default();
    if !features(adapter).is_empty() {
        let has = adapter.limits();
        limits.max_blas_primitive_count = has.max_blas_primitive_count;
        limits.max_blas_geometry_count = has.max_blas_geometry_count;
        limits.max_tlas_instance_count = has.max_tlas_instance_count.min(STILL);
        limits.max_acceleration_structures_per_shader_stage = 2;
    }
    limits
}
/// What a mesh buffer needs so that rays can hit it.
pub(super) fn input(d: &gpu::Device) -> Use {
    if d.features().contains(gpu::Features::EXPERIMENTAL_RAY_QUERY)
        && ray_limits_supported(&d.limits())
    {
        Use::BLAS_INPUT
    } else {
        Use::empty()
    }
}

/// One triangle as a ray sees it: a normal, and a colour with its glow.
pub(super) type Facet = [u32; 2];
pub(super) fn facets(mesh: &Mesh) -> Vec<Facet> {
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|tri| {
            let v = tri.map(|i| &mesh.vertices[i as usize]);
            let [a, b, c] = v.map(|v| Vec3::from(v.position));
            let shading: Vec3 = v.iter().map(|v| Vec3::from(v.normal)).sum();
            let flat = (b - a).cross(c - a).normalize_or(Vec3::Y);
            let n = if flat.dot(shading) < 0. { -flat } else { flat };
            let tint = v.iter().map(|v| Vec4::from(v.tint)).sum::<Vec4>() / 3.;
            let glow = v.iter().map(|v| v.params[2]).fold(0., f32::max);
            [octahedral(n), colour(tint.truncate(), glow)]
        })
        .collect()
}
fn octahedral(n: Vec3) -> u32 {
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs()).max(1e-9);
    let sign = |x: f32| if x < 0. { -1. } else { 1. };
    let (x, y) = if n.y >= 0. {
        (n.x, n.z)
    } else {
        ((1. - n.z.abs()) * sign(n.x), (1. - n.x.abs()) * sign(n.z))
    };
    let pack = |x: f32| u32::from((x.clamp(-1., 1.) * 32767.).round() as i16 as u16);
    pack(x) | pack(y) << 16
}
fn colour(c: Vec3, glow: f32) -> u32 {
    let byte = |x: f32| (x.clamp(0., 1.) * 255.).round() as u32;
    byte(c.x) | byte(c.y) << 8 | byte(c.z) << 16 | byte(glow / 8.) << 24
}

/// A mesh in the ray scene. `base` is its first facet, as of `edition`.
pub(super) struct Body {
    blas: gpu::Blas,
    base: u32,
    edition: u32,
}
/// A rounded volume on one bone. Nobody's lashes need to cast a shadow, but
/// their arms, skirt and head do.
#[derive(Clone, Copy)]
pub(super) struct Limb {
    joint: usize,
    shape: Mat4,
    tint: Vec3,
    /// Hidden by a dress, which it must not shade from behind.
    covered: bool,
}
impl Limb {
    pub fn posed(&self, bones: &[Mat4; PALETTE]) -> (Mat4, Vec3) {
        (bones[self.joint] * self.shape, self.tint)
    }
    /// The rays that see it. A dress skips what its own wearer has under it.
    /// Six masks go round, so a dancer still shades the one they hold.
    pub fn mask(&self, id: usize) -> u8 {
        if self.covered {
            4 << (id % 6)
        } else {
            SEEN | SHADES
        }
    }
    /// For cloth to rest on. The ellipsoids sit inside a body so that it does
    /// not shade itself, but a comb stands right on the hair. A whole skirt is
    /// no ellipsoid.
    pub fn solid(&self, bones: &[Mat4; PALETTE]) -> Option<Mat4> {
        let size = if self.joint == 26 { 1. } else { 1.18 };
        let grown = || self.posed(bones).0 * Mat4::from_scale(Vec3::splat(size));
        (self.joint != BONES).then(grown)
    }
}
/// The colour a costume's cloth comes to from across the room.
pub(super) fn worn(kind: &str) -> Vec3 {
    match kind {
        "skin" => glam::vec3(0.74, 0.55, 0.46),
        "hair" => Vec3::ONE,
        "bridal" => Vec3::splat(0.95),
        "dress" => Vec3::splat(0.55),
        _ => Vec3::splat(0.25),
    }
}
pub(super) fn limbs(
    vertices: &[SkinVertex],
    indices: &[u16],
    tints: &[(std::ops::Range<u32>, Vec3)],
) -> Vec<Limb> {
    #[derive(Clone, Copy, Default)]
    struct Mass {
        n: f32,
        sum: Vec3,
        outer: Mat3,
        tint: Vec3,
    }
    let mut mass = [Mass {
        outer: Mat3::ZERO,
        ..Default::default()
    }; PALETTE];
    for (range, tint) in tints {
        for tri in indices[range.start as usize..range.end as usize]
            .as_chunks::<3>()
            .0
        {
            let v = tri.map(|i| &vertices[i as usize]);
            let [a, b, c] = v.map(|v| Vec3::from(v.pos));
            let area = (b - a).cross(c - a).length();
            for v in v {
                let k = (0..4)
                    .max_by(|&a, &b| v.weights[a].total_cmp(&v.weights[b]))
                    .unwrap();
                let Some(m) = mass.get_mut(usize::from(v.joints[k])) else {
                    continue;
                };
                let p = Vec3::from(v.pos);
                m.n += area;
                m.sum += p * area;
                m.outer += Mat3::from_cols(p * p.x, p * p.y, p * p.z) * area;
                m.tint += *tint * area;
            }
        }
    }
    // Only dresses hang from a joint of their own.
    let dress = mass[BONES].n > 1e-4;
    mass.iter()
        .enumerate()
        .filter(|(_, m)| m.n > 1e-4)
        .filter_map(|(joint, m)| {
            let c = m.sum / m.n;
            let spread = m.outer * m.n.recip() - Mat3::from_cols(c * c.x, c * c.y, c * c.z);
            let (axes, variance) = principal(spread);
            // The variance across a hollow shell is a third of its radius squared.
            let half = (variance.max(Vec3::ZERO) * 3.).map(f32::sqrt) * 0.88;
            (half.max_element() > 0.035).then(|| Limb {
                joint,
                shape: Mat4::from_translation(c)
                    * Mat4::from_mat3(axes)
                    * Mat4::from_scale(half.max(Vec3::splat(0.012))),
                tint: m.tint / m.n,
                covered: dress && matches!(joint, 0..=4 | 27..=32 | BONES),
            })
        })
        .collect()
}
/// Jacobi rotations of a symmetric matrix: its axes, and the spread along each.
fn principal(mut m: Mat3) -> (Mat3, Vec3) {
    let mut axes = Mat3::IDENTITY;
    for _ in 0..8 {
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            let off = m.col(q)[p];
            if off.abs() < 1e-12 {
                continue;
            }
            let angle = 0.5 * (2. * off).atan2(m.col(q)[q] - m.col(p)[p]);
            let (s, c) = angle.sin_cos();
            let mut r = Mat3::IDENTITY;
            r.col_mut(p)[p] = c;
            r.col_mut(q)[q] = c;
            r.col_mut(q)[p] = s;
            r.col_mut(p)[q] = -s;
            m = r.transpose() * m * r;
            axes *= r;
        }
    }
    if axes.determinant() < 0. {
        axes.x_axis = -axes.x_axis;
    }
    (axes, glam::vec3(m.x_axis.x, m.y_axis.y, m.z_axis.z))
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Bulb {
    at: Vec3,
    core: f32,
    intensity: Vec3,
    radius: f32,
    axis: Vec3,
    pad: f32,
}

/// Two half floats a pixel, see `trail` in mirrored.wgsl.
const TRAIL: gpu::TextureFormat = gpu::TextureFormat::R32Uint;

struct Canvas {
    /// The size and depth buffer these groups were made for.
    depth: gpu::TextureView,
    size: [u32; 2],
    full: [u32; 2],
    trace: gpu::BindGroup,
    mirror: [gpu::BindGroup; 2],
    /// What the polished things showed: colour and distances, now and before.
    shown: [[gpu::Texture; 2]; 2],
    gather: [gpu::BindGroup; 2],
    smooth: [[gpu::BindGroup; PASSES]; 2],
    lit: [gpu::TextureView; 2],
}

pub(super) struct Rays {
    still: gpu::Tlas,
    live: gpu::Tlas,
    caps: [u32; 2],
    counts: [usize; 2],
    facets: gpu::Buffer,
    /// The next free facet, and how often the list has started over.
    top: u32,
    edition: u32,
    ball_facets: u32,
    /// What each instance is made of: still ones first, then live ones.
    bodies: gpu::Buffer,
    ball: gpu::Blas,
    pending: Vec<Pending>,
    /// Whatever turns or bobs in the room moves with the live scene.
    turning: Vec<(gpu::Blas, Instance, [u32; 4])>,
    props: Vec<(gpu::Blas, Instance, [u32; 4])>,
    placed: Vec<gpu::TlasInstance>,
    info: Vec<[u32; 4]>,
    flames_buf: Vec<Bulb>,
    bulbs: gpu::Buffer,
    cells: gpu::Buffer,
    layouts: [gpu::BindGroupLayout; 4],
    trace: gpu::ComputePipeline,
    mirror: gpu::ComputePipeline,
    gather: gpu::ComputePipeline,
    smooth: [gpu::ComputePipeline; PASSES],
    /// The second and last pass on High, which reaches as far as the third on Ultra.
    smooth_high: gpu::ComputePipeline,
    canvas: Option<Canvas>,
    room: Option<(u32, u64, u64)>,
    lamps: Option<((u32, u64), bool)>,
    /// Where each standing candelabra burns, and that point on the model.
    stands: Vec<Vec3>,
    wicks: Vec3,
    flames: usize,
    turn: usize,
}
struct Pending {
    blas: gpu::Blas,
    size: gpu::BlasTriangleGeometrySizeDescriptor,
    v: gpu::Buffer,
    i: gpu::Buffer,
}
impl Pending {
    fn new(
        d: &gpu::Device,
        v: &gpu::Buffer,
        i: &gpu::Buffer,
        (format, n): (gpu::IndexFormat, u32),
    ) -> Self {
        let size = gpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: gpu::VertexFormat::Float32x3,
            vertex_count: (v.size() / size_of::<Vertex>() as u64) as u32,
            index_format: Some(format),
            index_count: Some(n - n % 3),
            flags: gpu::AccelerationStructureGeometryFlags::OPAQUE,
        };
        let blas = d.create_blas(
            &gpu::CreateBlasDescriptor {
                label: Some("Mesh for rays"),
                flags: gpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: gpu::AccelerationStructureUpdateMode::Build,
            },
            gpu::BlasGeometrySizeDescriptors::Triangles {
                descriptors: vec![size.clone()],
            },
        );
        Self {
            blas,
            size,
            v: v.clone(),
            i: i.clone(),
        }
    }
}

fn sphere() -> Mesh {
    // An icosahedron split twice is round enough at half resolution.
    let g = (1. + 5_f32.sqrt()) / 2.;
    let mut p: Vec<Vec3> = [
        [-1., g, 0.],
        [1., g, 0.],
        [-1., -g, 0.],
        [1., -g, 0.],
        [0., -1., g],
        [0., 1., g],
        [0., -1., -g],
        [0., 1., -g],
        [g, 0., -1.],
        [g, 0., 1.],
        [-g, 0., -1.],
        [-g, 0., 1.],
    ]
    .map(|p| Vec3::from(p).normalize())
    .to_vec();
    let mut f: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    f = f
        .iter()
        .flat_map(|&[a, b, c]| {
            let mut mid = |a: u32, b: u32| {
                p.push((p[a as usize] + p[b as usize]).normalize());
                p.len() as u32 - 1
            };
            let (x, y, z) = (mid(a, b), mid(b, c), mid(c, a));
            [[a, x, z], [b, y, x], [c, z, y], [x, y, z]]
        })
        .collect();
    Mesh {
        vertices: p
            .iter()
            .map(|p| Vertex {
                position: p.to_array(),
                normal: p.to_array(),
                tint: [1.; 4],
                ..Zeroable::zeroed()
            })
            .collect(),
        indices: f.into_flattened(),
        ..Default::default()
    }
}

impl Rays {
    pub fn new(d: &gpu::Device, q: &gpu::Queue) -> Option<Self> {
        if input(d).is_empty() {
            return None;
        }
        let tlas = |n| {
            d.create_tlas(&gpu::CreateTlasDescriptor {
                label: Some("Room for rays"),
                max_instances: n,
                flags: gpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
                update_mode: gpu::AccelerationStructureUpdateMode::Build,
            })
        };
        let stage = gpu::ShaderStages::COMPUTE;
        let texture = |view_dimension, sample_type| gpu::BindingType::Texture {
            sample_type,
            view_dimension,
            multisampled: false,
        };
        let flat = gpu::TextureSampleType::Float { filterable: false };
        let layers = (stage, texture(gpu::TextureViewDimension::D2Array, flat));
        let screen = (stage, texture(gpu::TextureViewDimension::D2, flat));
        let depth = (
            stage,
            texture(gpu::TextureViewDimension::D2, gpu::TextureSampleType::Depth),
        );
        let volume = (
            stage,
            texture(
                gpu::TextureViewDimension::D3,
                gpu::TextureSampleType::Float { filterable: true },
            ),
        );
        let buffer = |ty| {
            (
                stage,
                gpu::BindingType::Buffer {
                    ty,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            )
        };
        let uniform = buffer(Buf::Uniform);
        let list = buffer(Buf::Storage { read_only: true });
        let scene = (
            stage,
            gpu::BindingType::AccelerationStructure {
                vertex_return: false,
            },
        );
        let sampler = (
            stage,
            gpu::BindingType::Sampler(gpu::SamplerBindingType::Filtering),
        );
        let written = |view_dimension, format| {
            (
                stage,
                gpu::BindingType::StorageTexture {
                    access: gpu::StorageTextureAccess::WriteOnly,
                    format,
                    view_dimension,
                },
            )
        };
        let output = written(gpu::TextureViewDimension::D2Array, pipeline::HDR);
        let picture = written(gpu::TextureViewDimension::D2, pipeline::HDR);
        let trail = written(gpu::TextureViewDimension::D2, TRAIL);
        let shown = (
            stage,
            texture(
                gpu::TextureViewDimension::D2,
                gpu::TextureSampleType::Float { filterable: true },
            ),
        );
        let marks = (
            stage,
            texture(gpu::TextureViewDimension::D2, gpu::TextureSampleType::Uint),
        );
        let layouts = [
            pipeline::layout(
                d,
                "Rays",
                &[
                    uniform, depth, screen, volume, volume, sampler, scene, scene, list, list,
                    list, list, output,
                ],
            ),
            pipeline::layout(
                d,
                "Gathered light",
                &[uniform, depth, screen, layers, layers, output],
            ),
            pipeline::layout(d, "Smoothed light", &[uniform, layers, output, layers]),
            pipeline::layout(
                d,
                "Reflections",
                &[
                    uniform, depth, screen, volume, volume, sampler, scene, scene, list, list,
                    picture, trail, shown, marks, layers,
                ],
            ),
        ];
        let module = |label, body: &str| {
            pipeline::own_shader(
                d,
                gpu::ShaderModuleDescriptor {
                    label: Some(label),
                    source: gpu::ShaderSource::Wgsl(body.into()),
                },
            )
        };
        let casting = module(
            "Rays",
            concat!(
                "enable wgpu_ray_query;\n",
                include_str!("frame.wgsl"),
                "\n",
                include_str!("harmonics.wgsl"),
                "\n",
                include_str!("sight.wgsl"),
                "\n",
                include_str!("rays.wgsl")
            ),
        );
        let mirroring = module(
            "Reflections",
            concat!(
                "enable wgpu_ray_query;\n",
                include_str!("frame.wgsl"),
                "\n",
                include_str!("sight.wgsl"),
                "\n",
                include_str!("mirrored.wgsl")
            ),
        );
        let settling = module(
            "Gathered light",
            concat!(
                include_str!("frame.wgsl"),
                "\n",
                include_str!("harmonics.wgsl"),
                "\n",
                include_str!("gather.wgsl")
            ),
        );
        let compute = |module, entry, layout, constants: &[(&str, f64)]| {
            d.create_compute_pipeline(&gpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&d.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
                    label: Some(entry),
                    bind_group_layouts: &[Some(layout)],
                    immediate_size: 0,
                })),
                module,
                entry_point: Some(entry),
                compilation_options: gpu::PipelineCompilationOptions {
                    constants,
                    ..Default::default()
                },
                cache: None,
            })
        };
        let smooth = |reach: i32, last: bool| {
            let constants = [("REACH", f64::from(reach)), ("LAST", f64::from(last))];
            compute(&settling, "smooth_light", &layouts[2], &constants)
        };
        let round = sphere();
        let (v, i) = (
            init(
                d,
                "Limb",
                Use::VERTEX | Use::BLAS_INPUT,
                cast_slice(&round.vertices),
            ),
            init(
                d,
                "Limb",
                Use::INDEX | Use::BLAS_INPUT,
                cast_slice(&round.indices),
            ),
        );
        let first = Pending::new(d, &v, &i, (gpu::IndexFormat::Uint32, i.size() as u32 / 4));
        let known = facets(&round);
        let facets = storage(d, "Facets", Use::STORAGE, FACETS * 8);
        q.write_buffer(&facets, 0, cast_slice(&known));
        let max = d.limits().max_tlas_instance_count;
        let caps = [STILL.min(max), LIVE.min(max)];
        Some(Self {
            still: tlas(caps[0]),
            live: tlas(caps[1]),
            caps,
            counts: [0; 2],
            facets,
            top: known.len() as u32,
            edition: 1,
            ball_facets: known.len() as u32,
            bodies: storage(d, "Bodies", Use::STORAGE, u64::from(STILL + LIVE) * 16),
            ball: first.blas.clone(),
            pending: vec![first],
            turning: vec![],
            props: vec![],
            placed: vec![],
            info: vec![],
            flames_buf: vec![],
            bulbs: storage(
                d,
                "Bulbs",
                Use::STORAGE,
                ((BULBS + FLAMES) * size_of::<Bulb>()) as u64,
            ),
            cells: storage(
                d,
                "Lamps in reach",
                Use::STORAGE,
                (GRID.iter().product::<usize>() * PER_CELL * 2) as u64,
            ),
            trace: compute(&casting, "trace", &layouts[0], &[]),
            mirror: compute(&mirroring, "mirror", &layouts[3], &[]),
            gather: compute(&settling, "gather", &layouts[1], &[]),
            smooth: std::array::from_fn(|i| smooth(1 << i, i + 1 == PASSES)),
            smooth_high: smooth(4, true),
            layouts,
            canvas: None,
            room: None,
            lamps: None,
            stands: vec![],
            wicks: (0..5)
                .filter_map(dream_scenery::wick)
                .map(|[x, y, z, _]| glam::vec3(x, y + 0.05, z) / 5.)
                .sum(),
            flames: 1,
            turn: 0,
        })
    }

    /// Where a mesh keeps its facets, or why it did not fit.
    fn enlist(&mut self, d: &gpu::Device, q: &gpu::Queue, mesh: &mut Geometry) -> Enlist {
        if let Some(body) = &mesh.body
            && body.edition == self.edition
        {
            return Enlist::Placed(body.base);
        }
        let end = match alloc_facets(self.top, mesh.facets.len(), self.ball_facets, FACETS) {
            Enlist::Placed(end) => end,
            other => return other,
        };
        let body = mesh.body.get_or_insert_with(|| {
            let pending = Pending::new(d, &mesh.v, &mesh.i, (mesh.index_format, mesh.n));
            let blas = pending.blas.clone();
            self.pending.push(pending);
            Body {
                blas,
                base: 0,
                edition: 0,
            }
        });
        q.write_buffer(
            &self.facets,
            u64::from(self.top) * 8,
            cast_slice(&mesh.facets),
        );
        body.base = std::mem::replace(&mut self.top, end);
        body.edition = self.edition;
        Enlist::Placed(body.base)
    }

    /// Every solid instance with what it is made of, or false when the facets
    /// of long-gone meshes fill the list. In a `fresh` list, what does not fit
    /// stays out, and the rest keeps its traced light.
    fn place(
        &mut self,
        (d, q): (&gpu::Device, &gpu::Queue),
        scene: &Instances,
        meshes: &mut BTreeMap<Shape, Geometry>,
        out: &mut Vec<(gpu::Blas, Instance, [u32; 4])>,
        fresh: bool,
    ) -> bool {
        out.clear();
        for (key, range) in &scene.draws[..scene.alpha_start] {
            let slice = &scene.scratch[range.start as usize..range.end as usize];
            if !slice.iter().any(solid) {
                continue;
            }
            let mesh = meshes.get_mut(key).expect("uploaded geometry");
            if mesh.facets.is_empty() {
                continue;
            }
            let base = match self.enlist(d, q, mesh) {
                Enlist::Placed(base) => base,
                Enlist::TooLarge => continue,
                Enlist::Full if fresh => continue,
                Enlist::Full => return false,
            };
            let blas = &mesh.body.as_ref().unwrap().blas;
            for row in slice {
                if !solid(row) {
                    continue;
                }
                let own = row.params[0] >= 0.;
                let dyed = row.params[0] == -2.;
                let glow = if own { row.params[2] } else { 0. };
                let info = [
                    base,
                    colour(Vec4::from(row.tint).truncate(), glow),
                    u32::from(own) | u32::from(dyed) << 1,
                    0,
                ];
                out.push((blas.clone(), *row, info));
            }
        }
        true
    }

    /// Bring both scenes up to date.
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        &mut self,
        (d, q): (&gpu::Device, &gpu::Queue),
        cmd: &mut gpu::CommandEncoder,
        room_key: (u32, u64, u64),
        [room, foreground]: [&Instances; 2],
        meshes: &mut BTreeMap<Shape, Geometry>,
        people: impl Iterator<Item = (Mat4, Vec3, u8)>,
        time: f32,
    ) {
        let mut props = std::mem::take(&mut self.props);
        let mut fixed = vec![];
        let mut fresh = false;
        let changed = loop {
            let changed = fresh || self.room != Some(room_key);
            if (!changed || self.place((d, q), room, meshes, &mut fixed, fresh))
                && self.place((d, q), foreground, meshes, &mut props, fresh)
            {
                break changed;
            }
            self.edition = self.edition.wrapping_add(1).max(1);
            self.top = self.ball_facets;
            fresh = true;
        };
        if changed {
            self.turning.clear();
            let mut placed = std::mem::take(&mut self.placed);
            let mut info = std::mem::take(&mut self.info);
            placed.clear();
            info.clear();
            for (blas, row, meta) in fixed {
                if turns(&row) {
                    self.turning.push((blas, row, meta));
                } else if placed.len() < self.caps[0] as usize {
                    let i = placed.len();
                    placed.push(instance(&blas, row.transform, i, stops(&meta)));
                    info.push(meta);
                }
            }
            fill(
                &mut self.still,
                &mut self.counts[0],
                q,
                &self.bodies,
                0,
                &mut placed,
                &info,
            );
            self.placed = placed;
            self.info = info;
            self.room = Some(room_key);
        }
        self.burn(q, foreground);
        let mut placed = std::mem::take(&mut self.placed);
        let mut info = std::mem::take(&mut self.info);
        placed.clear();
        info.clear();
        let cap = self.caps[1] as usize;
        for (at, tint, mask) in people {
            if placed.len() >= cap {
                break;
            }
            let i = placed.len();
            let meta = [0, colour(tint, 0.), 0, 0];
            placed.push(instance(&self.ball, at, i, mask));
            info.push(meta);
        }
        for (blas, row, meta) in props.iter().chain(&self.turning) {
            if placed.len() >= cap {
                break;
            }
            let i = placed.len();
            placed.push(instance(blas, moved(row, time), i, stops(meta)));
            info.push(*meta);
        }
        fill(
            &mut self.live,
            &mut self.counts[1],
            q,
            &self.bodies,
            STILL,
            &mut placed,
            &info,
        );
        self.placed = placed;
        self.info = info;
        self.props = props;
        let pending = std::mem::take(&mut self.pending);
        let entries: Vec<_> = pending
            .iter()
            .map(|p| gpu::BlasBuildEntry {
                blas: &p.blas,
                geometry: gpu::BlasGeometries::TriangleGeometries(vec![
                    gpu::BlasTriangleGeometry {
                        size: &p.size,
                        vertex_buffer: &p.v,
                        first_vertex: 0,
                        vertex_stride: size_of::<Vertex>() as u64,
                        index_buffer: Some(&p.i),
                        first_index: Some(0),
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    },
                ]),
            })
            .collect();
        let scenes: &[&gpu::Tlas] = if changed {
            &[&self.still, &self.live]
        } else {
            &[&self.live]
        };
        cmd.build_acceleration_structures(entries.iter(), scenes.iter().copied());
    }

    /// The lamps of the room and the candles that stand about in it. A power
    /// cut leaves what burns, and gives each cell room for all of that.
    pub fn light(
        &mut self,
        q: &gpu::Queue,
        key: (u32, u64),
        dark: bool,
        lamps: &[Lamp],
        rooms: [&Instances; 2],
    ) {
        let stands: Vec<_> = rooms
            .iter()
            .flat_map(|room| {
                room.draws
                    .iter()
                    .filter(|(shape, _)| matches!(shape, Shape::Recipe("candelabra", _, _, false)))
                    .flat_map(|(_, rows)| &room.scratch[rows.start as usize..rows.end as usize])
            })
            .filter(|row| super::live_instance(row))
            .map(|row| row.transform.transform_point3(self.wicks))
            .collect();
        let still = self.stands.len() == stands.len()
            && (self.stands.iter().zip(&stands)).all(|(a, b)| a.distance_squared(*b) < 0.0004);
        if self.lamps == Some((key, dark)) && still {
            return;
        }
        self.lamps = Some((key, dark));
        let candles = stands.iter().map(|&at| Lamp {
            at,
            intensity: glam::vec3(2.1, 1.06, 0.48),
            axis: Vec3::ZERO,
            // With the power out nothing else drowns their far light.
            radius: if dark { 9. } else { 4.6 },
            core: 0.5,
            flame: true,
        });
        let lamps: Vec<_> = lamps
            .iter()
            .filter(|l| l.flame || !dark)
            .cloned()
            .chain(candles)
            .collect();
        self.stands = stands;
        let bulbs: Vec<_> = lamps
            .iter()
            .take(BULBS)
            .map(|l| Bulb {
                at: l.at,
                core: l.core,
                intensity: l.intensity,
                radius: l.radius,
                axis: l.axis,
                pad: 0.,
            })
            .collect();
        if !bulbs.is_empty() {
            q.write_buffer(&self.bulbs, 0, cast_slice(&bulbs));
        }
        q.write_buffer(&self.cells, 0, cast_slice(&reach(&lamps)));
    }

    /// Every fire in the scene lights it. Candles are among the lamps.
    fn burn(&mut self, q: &gpu::Queue, scene: &Instances) {
        let rows = scene.draws[scene.alpha_start..]
            .iter()
            .flat_map(|(_, r)| &scene.scratch[r.start as usize..r.end as usize]);
        self.flames_buf.clear();
        self.flames_buf.extend(
            rows.filter(|row| row.params[3] == 31. && row.params[1] > 0.1)
                .map(|row| Bulb {
                    at: row.transform.w_axis.truncate(),
                    core: 0.5 * row.params[1],
                    intensity: Vec4::from(row.tint).truncate()
                        * glam::vec3(1., 0.44, 0.13)
                        * (6. * row.params[1]),
                    radius: 11.,
                    axis: Vec3::ZERO,
                    pad: 0.,
                }),
        );
        self.flames_buf
            .sort_by(|a, b| b.intensity.x.total_cmp(&a.intensity.x));
        self.flames_buf.truncate(FLAMES);
        let n = self.flames_buf.len();
        if n + self.flames == 0 {
            return;
        }
        self.flames = n;
        self.flames_buf.resize(n.max(1), Zeroable::zeroed());
        self.flames_buf[0].pad = n as f32;
        let at = (BULBS * size_of::<Bulb>()) as u64;
        q.write_buffer(&self.bulbs, at, cast_slice(&self.flames_buf));
    }

    /// True when the stage needs a bind group with a new texture.
    pub fn fit(
        &mut self,
        d: &gpu::Device,
        frame: &gpu::Buffer,
        fields: &[gpu::TextureView; 2],
        (depth, stride): (&gpu::TextureView, &gpu::TextureView),
        (w, h): (u32, u32),
        linear: &gpu::Sampler,
    ) -> bool {
        let size = [w.div_ceil(2), h.div_ceil(2)];
        if self
            .canvas
            .as_ref()
            .is_some_and(|c| c.size == size && c.full == [w, h] && c.depth == *depth)
        {
            return false;
        }
        let usage = Tex::TEXTURE_BINDING | Tex::STORAGE_BINDING;
        let sheet = |layers| layered(d, size, layers, usage);
        // Mirror history textures are written and copied by compute, never rendered to.
        let image = |format, usage| {
            d.create_texture(&gpu::TextureDescriptor {
                label: Some("Reflections"),
                size: gpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: gpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let shown = [Tex::STORAGE_BINDING | Tex::COPY_SRC, Tex::COPY_DST]
            .map(|u| [pipeline::HDR, TRAIL].map(|f| image(f, Tex::TEXTURE_BINDING | u)));
        let [[mirrored, trail], [past_mirrored, past_trail]] = shown
            .each_ref()
            .map(|t| t.each_ref().map(|t| t.create_view(&Default::default())));
        let past = [sheet(4), sheet(4)];
        let work = [sheet(3), sheet(2)];
        // `trace` writes `work[0]`, `gather` reads it into `past[turn]`, and
        // `smooth[0]` overwrites `work[0]` after `gather` finishes — saving
        // one full 3-layer HDR history sheet (~19.2 MB at 2263x1414 Ultra).
        let raw = &work[0];
        let camera = frame.as_entire_binding();
        let common = [
            camera.clone(),
            TV(depth),
            TV(stride),
            TV(&fields[0]),
            TV(&fields[1]),
            S(linear),
            self.still.as_binding(),
            self.live.as_binding(),
            self.facets.as_entire_binding(),
            self.bodies.as_entire_binding(),
        ];
        let mut trace_entries = common.to_vec();
        trace_entries.extend([
            self.bulbs.as_entire_binding(),
            self.cells.as_entire_binding(),
            TV(raw),
        ]);
        let trace = pipeline::group(d, &self.layouts[0], &trace_entries);
        let mirror = std::array::from_fn(|i| {
            let mut entries = common.to_vec();
            entries.extend([
                TV(&mirrored),
                TV(&trail),
                TV(&past_mirrored),
                TV(&past_trail),
                TV(&past[i]),
            ]);
            pipeline::group(d, &self.layouts[3], &entries)
        });
        let gather = std::array::from_fn(|i| {
            pipeline::group(
                d,
                &self.layouts[1],
                &[
                    camera.clone(),
                    TV(depth),
                    TV(stride),
                    TV(raw),
                    TV(&past[1 - i]),
                    TV(&past[i]),
                ],
            )
        });
        let smooth = std::array::from_fn(|i| {
            std::array::from_fn(|pass| {
                let from = if pass == 0 {
                    &past[i]
                } else {
                    &work[(pass + 1) % 2]
                };
                pipeline::group(
                    d,
                    &self.layouts[2],
                    &[camera.clone(), TV(from), TV(&work[pass % 2]), TV(&past[i])],
                )
            })
        });
        let [_, lit] = work;
        const { assert!(PASSES.is_multiple_of(2)) };
        self.canvas = Some(Canvas {
            depth: depth.clone(),
            size,
            full: [w, h],
            trace,
            mirror,
            shown,
            gather,
            smooth,
            lit: [lit, mirrored],
        });
        true
    }

    /// The light on every surface, and what the polished ones reflect.
    pub fn lit(&self) -> Option<&[gpu::TextureView; 2]> {
        self.canvas.as_ref().map(|c| &c.lit)
    }

    /// Release the ray targets and history when rays are turned off or bent.
    pub fn drop_canvas(&mut self) -> bool {
        self.canvas.take().is_some()
    }

    pub fn cast(
        &mut self,
        cmd: &mut gpu::CommandEncoder,
        times: &mut super::gpu_profile::Passes,
        ultra: bool,
        fresh: bool,
    ) {
        let Some(canvas) = &self.canvas else { return };
        let half = canvas.size.map(|x| x.div_ceil(8));
        // Warp-packed dispatches: on High steady frames, rays dispatches half
        // the width (2x1 checkerboard pairs) so every warp traces at 100% SIMD
        // occupancy; mirrors dispatches (w/2 x h) on Ultra (2x1 pairs) and
        // (w/2 x h/2) on High (2x2 quads).
        let trace_groups = if !ultra && !fresh {
            [canvas.size[0].div_ceil(16), canvas.size[1].div_ceil(8)]
        } else {
            half
        };
        let mirror_groups = if ultra {
            [canvas.full[0].div_ceil(16), canvas.full[1].div_ceil(8)]
        } else {
            [canvas.full[0].div_ceil(16), canvas.full[1].div_ceil(16)]
        };
        self.turn = 1 - self.turn;
        let mut run = |name, pipeline, group, [w, h]: [u32; 2]| {
            let mut c = cmd.begin_compute_pass(&gpu::ComputePassDescriptor {
                label: Some(name),
                timestamp_writes: times.compute(name),
            });
            c.set_pipeline(pipeline);
            c.set_bind_group(0, group, &[]);
            c.dispatch_workgroups(w, h, 1);
        };
        run("rays", &self.trace, &canvas.trace, trace_groups);
        run("gather", &self.gather, &canvas.gather[self.turn], half);
        // Serialize mirrors after rays+gather via sync_lit so two ray-query
        // passes never thrash the RT cache concurrently.
        run(
            "mirrors",
            &self.mirror,
            &canvas.mirror[self.turn],
            mirror_groups,
        );
        if ultra {
            for (pipe, group) in self.smooth.iter().zip(&canvas.smooth[self.turn]) {
                run("smooth", pipe, group, half);
            }
        } else {
            // High traces half-res GI in a 2-frame checkerboard; 2 bilateral
            // passes (reach 1 & 4) smooth parity and broad bounce into work[1].
            run(
                "smooth",
                &self.smooth[0],
                &canvas.smooth[self.turn][0],
                half,
            );
            run(
                "smooth",
                &self.smooth_high,
                &canvas.smooth[self.turn][1],
                half,
            );
        }
        let [now, before] = &canvas.shown;
        for (from, to) in now.iter().zip(before) {
            cmd.copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), from.size());
        }
    }
}

/// Traced light in the layers that `rays.wgsl` and `gather.wgsl` describe. Finished
/// light has two: brightness by direction, and colour with depth and openness.
fn layered(d: &gpu::Device, [w, h]: [u32; 2], layers: u32, usage: Tex) -> gpu::TextureView {
    d.create_texture(&gpu::TextureDescriptor {
        label: Some("Traced light"),
        size: gpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: layers,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: gpu::TextureDimension::D2,
        format: pipeline::HDR,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
    .create_view(&gpu::TextureViewDescriptor {
        dimension: Some(gpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}
/// The same as `Rays::lit`, for whoever goes without.
pub(super) fn untraced(d: &gpu::Device) -> [gpu::TextureView; 2] {
    let blank = target(d, 1, 1, pipeline::HDR, Tex::TEXTURE_BINDING);
    [
        layered(d, [1, 1], 2, Tex::TEXTURE_BINDING),
        blank.create_view(&Default::default()),
    ]
}

/// Water, painted mountains, the boxes that hold flame and smoke, and the
/// thing in your own hand stay out.
fn solid(i: &Instance) -> bool {
    !matches!(i.params[3], 31. | 35. | 36. | 39. | 49. | 185.0..=193.)
        && !matches!(i.motion[3], HELD | -2.)
}
/// A lamp is seen, but its own globe must not shade what it lights.
fn stops(info: &[u32; 4]) -> u8 {
    let glows = info[2] & 1 != 0 && info[1] >> 24 != 0;
    if glows { SEEN } else { SEEN | SHADES }
}
fn turns(row: &Instance) -> bool {
    let [_, _, spin, bob] = row.motion;
    bob >= 0. && (spin != 0. || bob != 0.)
}
/// `landmarkMotion` in hotel.wgsl.
fn moved(row: &Instance, time: f32) -> Mat4 {
    if !turns(row) {
        return row.transform;
    }
    let [x, z, spin, bob] = row.motion;
    let y = bob * (0.5 - 0.5 * (time * 0.86 + x * 0.23 + z * 0.19).cos());
    let pivot = glam::vec3(x, 0., z);
    Mat4::from_translation(pivot + Vec3::Y * y)
        * Mat4::from_rotation_y(-time * spin)
        * Mat4::from_translation(-pivot)
        * row.transform
}
fn instance(blas: &gpu::Blas, m: Mat4, index: usize, mask: u8) -> gpu::TlasInstance {
    let rows = m.transpose().to_cols_array();
    gpu::TlasInstance::new(
        blas,
        std::array::from_fn(|i| rows[i]),
        index as u32,
        mask,
        0,
        gpu::AccelerationStructureInstanceFlags::empty(),
    )
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Enlist {
    Placed(u32),
    TooLarge,
    Full,
}

fn alloc_facets(top: u32, count: usize, ball_facets: u32, cap: u64) -> Enlist {
    if count as u64 > cap.saturating_sub(u64::from(ball_facets)) {
        return Enlist::TooLarge;
    }
    match u32::try_from(u64::from(top) + count as u64) {
        Ok(end) if u64::from(end) <= cap => Enlist::Placed(end),
        _ => Enlist::Full,
    }
}

fn fill(
    scene: &mut gpu::Tlas,
    count: &mut usize,
    q: &gpu::Queue,
    bodies: &gpu::Buffer,
    first: u32,
    placed: &mut Vec<gpu::TlasInstance>,
    info: &[[u32; 4]],
) {
    let n = placed.len();
    if n > 0 {
        q.write_buffer(bodies, u64::from(first) * 16, cast_slice(info));
    }
    let slots = scene
        .get_mut_slice(0..n.max(*count))
        .expect("within the scene's capacity");
    for (slot, new) in slots
        .iter_mut()
        .zip(placed.drain(..).map(Some).chain(std::iter::repeat(None)))
    {
        *slot = new;
    }
    *count = n;
}

/// The brightest lamps that can reach each cell of air, by index.
fn reach(lamps: &[Lamp]) -> Vec<u16> {
    let mut near: Vec<Vec<(f32, u16)>> = vec![vec![]; GRID.iter().product()];
    for (index, l) in lamps.iter().enumerate().take(BULBS) {
        if l.radius <= 0. || !l.radius.is_finite() {
            continue;
        }
        let at = l.at - volume::ORIGIN;
        let lo = ((at - l.radius) / CELL).floor().max(Vec3::ZERO).as_uvec3();
        let hi = ((at + l.radius) / CELL).floor().max(Vec3::ZERO).as_uvec3();
        for z in lo.z as usize..=(hi.z as usize).min(GRID[2] - 1) {
            for y in lo.y as usize..=(hi.y as usize).min(GRID[1] - 1) {
                for x in lo.x as usize..=(hi.x as usize).min(GRID[0] - 1) {
                    let cell = glam::vec3(x as f32, y as f32, z as f32) * CELL;
                    let d2 = at.distance_squared(at.clamp(cell, cell + CELL));
                    let fade = 1. - d2 / (l.radius * l.radius);
                    if fade > 0. {
                        let power = l.intensity.dot(glam::vec3(0.21, 0.72, 0.07));
                        let light = power * fade * fade / (d2 + l.core * l.core);
                        near[(z * GRID[1] + y) * GRID[0] + x].push((light, index as u16));
                    }
                }
            }
        }
    }
    near.iter_mut()
        .flat_map(|list| {
            list.sort_by(|a, b| b.0.total_cmp(&a.0));
            std::array::from_fn::<u16, PER_CELL, _>(|i| list.get(i).map_or(u16::MAX, |l| l.1))
        })
        .collect()
}

const _: () = assert!(CAST + VISITORS <= 64);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limb_fits_a_tilted_shell() {
        let turn = Mat3::from_euler(glam::EulerRot::XYZ, 0.4, -0.9, 0.2);
        let half = glam::vec3(0.3, 0.1, 0.05);
        let ball = sphere();
        let vertices: Vec<_> = ball
            .vertices
            .iter()
            .map(|v| SkinVertex {
                pos: (turn * (Vec3::from(v.position) * half) + Vec3::Y).to_array(),
                weights: [1., 0., 0., 0.],
                joints: [7, 0, 0, 0],
                ..Zeroable::zeroed()
            })
            .collect();
        let indices: Vec<u16> = ball.indices.iter().map(|&i| i as u16).collect();
        let n = indices.len() as u32;
        let [limb] = limbs(&vertices, &indices, &[(0..n, Vec3::ONE)])[..] else {
            panic!("one joint, one limb")
        };
        assert_eq!(limb.joint, 7);
        assert!(limb.shape.w_axis.truncate().distance(Vec3::Y) < 0.01);
        let volume = limb.shape.determinant();
        assert!(
            (volume / half.element_product() - 1.).abs() < 0.35,
            "{volume}"
        );
        let long = [limb.shape.x_axis, limb.shape.y_axis, limb.shape.z_axis]
            .into_iter()
            .max_by(|a, b| a.length().total_cmp(&b.length()))
            .unwrap()
            .truncate()
            .normalize();
        assert!(long.dot(turn.x_axis).abs() > 0.99);
    }

    #[test]
    fn a_dress_is_shaded_by_arms_and_partners_but_not_by_its_own_wearer() {
        let ball = sphere();
        let body = |joints: &[usize]| {
            let (mut vertices, mut indices) = (vec![], vec![]);
            for &joint in joints {
                let first = vertices.len() as u16;
                vertices.extend(ball.vertices.iter().map(|v| SkinVertex {
                    pos: (Vec3::from(v.position) * 0.1).to_array(),
                    weights: [1., 0., 0., 0.],
                    joints: [joint as u8, 0, 0, 0],
                    ..Zeroable::zeroed()
                }));
                indices.extend(ball.indices.iter().map(|&i| first + i as u16));
            }
            let n = indices.len() as u32;
            limbs(&vertices, &indices, &[(0..n, Vec3::ONE)])
        };
        // Pelvis, elbow, thigh, and what only a dress has.
        let bride = body(&[1, 7, 27, BONES]);
        let groom = body(&[1, 7, 27]);
        assert_eq!((bride.len(), groom.len()), (4, 3));
        // As `marked` in rays.wgsl gives them to her cloth.
        let own = 4u8;
        for limb in &bride {
            assert_eq!(limb.mask(0) & !own == 0, limb.joint != 7, "{}", limb.joint);
        }
        for limb in &groom {
            assert_ne!(limb.mask(1) & !own, 0, "his {} is ignored", limb.joint);
        }
        // Another dress next to hers shades it too.
        assert!(bride.iter().all(|l| l.mask(4) & !own != 0));
    }

    #[test]
    fn each_cell_lists_only_lamps_that_reach_it_brightest_first() {
        let lamp = |x: f32, power: f32| Lamp {
            at: glam::vec3(x, 1., 0.),
            intensity: Vec3::splat(power),
            axis: Vec3::ZERO,
            radius: 3.,
            core: 0.5,
            flame: false,
        };
        let cells = reach(&[lamp(0., 1.), lamp(0.5, 4.), lamp(20., 1.)]);
        let at = |x: f32| {
            let c = ((glam::vec3(x, 1., 0.) - volume::ORIGIN) / CELL).as_uvec3();
            let i = (c.z as usize * GRID[1] + c.y as usize) * GRID[0] + c.x as usize;
            &cells[i * PER_CELL..][..3]
        };
        assert_eq!(at(0.), [1, 0, u16::MAX]);
        assert_eq!(at(20.), [2, u16::MAX, u16::MAX]);
        assert_eq!(at(10.), [u16::MAX; 3]);
    }

    #[test]
    fn only_chips_with_ray_hardware_trace() {
        for (chip, traces) in [
            ("Apple M1 Pro", false),
            ("Apple M2", false),
            ("Apple M3", true),
            ("Apple M4 Max", true),
            ("NVIDIA GeForce RTX 4070", true),
        ] {
            assert_eq!(in_hardware(chip), traces, "{chip}");
        }
    }

    #[test]
    fn pipelines_and_ray_fallback_work_with_default_limits_and_no_ray_queries() {
        let instance = gpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&gpu::RequestAdapterOptions {
            power_preference: gpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .expect("GPU adapter");
        let (d, q) = pollster::block_on(adapter.request_device(&gpu::DeviceDescriptor {
            label: Some("portable-defaults"),
            required_features: gpu::Features::empty(),
            required_limits: gpu::Limits::default(),
            experimental_features: gpu::ExperimentalFeatures::disabled(),
            ..Default::default()
        }))
        .expect("device with default limits and no ray queries");
        let scope = d.push_error_scope(gpu::ErrorFilter::Validation);
        let _pipelines = pipeline::Pipelines::new(
            &d,
            pipeline::StartupConfig {
                adapter: &adapter,
                output: pipeline::OUTPUT,
                reflections: 3,
                ultra: true,
                rt_enabled: false,
            },
        );
        assert!(input(&d).is_empty());
        assert!(Rays::new(&d, &q).is_none());
        let _fallback = untraced(&d);
        if let Some(err) = pollster::block_on(scope.pop()) {
            panic!("validation error under default limits without ray queries: {err}");
        }
    }

    #[test]
    fn facet_allocator_handles_overflow_oversized_meshes_and_bad_lamps() {
        assert_eq!(alloc_facets(80, 20, 80, 200), Enlist::Placed(100));
        assert_eq!(alloc_facets(190, 20, 80, 200), Enlist::Full);
        assert_eq!(alloc_facets(80, 121, 80, 200), Enlist::TooLarge);
        assert_eq!(alloc_facets(u32::MAX - 5, 10, 80, u64::MAX), Enlist::Full);

        let non_solid = Instance {
            params: [0., 0., 0., 31.],
            ..Zeroable::zeroed()
        };
        assert!(!solid(&non_solid));
        let held = Instance {
            motion: [0., 0., 0., HELD],
            ..Zeroable::zeroed()
        };
        assert!(!solid(&held));

        let bad = [
            Lamp {
                at: Vec3::ZERO,
                intensity: Vec3::ONE,
                axis: Vec3::ZERO,
                radius: 0.,
                core: 0.,
                flame: false,
            },
            Lamp {
                at: Vec3::ZERO,
                intensity: Vec3::ONE,
                axis: Vec3::ZERO,
                radius: f32::NAN,
                core: 0.5,
                flame: false,
            },
        ];
        assert!(reach(&bad).into_iter().all(|id| id == u16::MAX));
    }
}
