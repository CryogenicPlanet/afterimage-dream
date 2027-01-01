//! Portable wgpu renderer. A live surface and offscreen capture use exactly
//! the same passes. Only image presentation and QA perform CPU readback.
mod afterimage;
mod anamorphic;
mod crevice;
mod diffraction;
mod faces;
mod fluid;
mod probe;
mod gpu_profile;
mod horizon;
mod pipeline;
mod portals;
mod portraits;
mod practicals;
mod rays;
mod reflections;
mod reuse;
mod skylight;
mod slabs;
mod spectrum;
mod temporal;
mod texture;
mod venue;
mod volume;
mod wgsl_prune;
use crate::{
    data::{Resources, xz},
    environment::Lens,
    geometry::{self, Batch, Mesh, Shape},
    stage::{LightPoint, VISITORS, View},
    wardrobe::{
        CAST, PALETTE, StrikeMesh, Tear, Wardrobe, identity::Head, model_id,
        outfit::{Hides, PIECES},
        tulle::{self, Tulle},
        wearer::WEARER,
    },
};
use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use glam::{Mat4, Vec3, Vec4};
use pipeline::{Pipelines, group};
use portals::{DEEP, STAGE, VIEWS};
use std::{
    collections::{BTreeMap, VecDeque},
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};
use wgpu::{
    self as gpu,
    BindingResource::{Sampler as S, TextureView as TV},
    BufferUsages as Use, TextureUsages as Tex,
    util::DeviceExt,
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Frame {
    vp: Mat4,
    inv: Mat4,
    eye_time: Vec4,
    screen: [f32; 4],
    weather: [f32; 4],
    fire: Vec4,
    handheld: Vec4,
    hand_color: Vec4,
    impulse: Vec4,
    impulse_color: Vec4,
    focus: [f32; 4],
    scene: [f32; 4],
    clip: Vec4,
    silver: Vec4,
    flux: [f32; 4],
    rewrite: [f32; 4],
    past: Mat4,
    source: Vec4,
    bend: [f32; 4],
    hinge: [f32; 4],
    fabric: [f32; 4],
    sky: horizon::SkyFrame,
    open_air: [f32; 4],
    streets: [crate::thoroughfare::Street; 8],
    traffic: [crate::thoroughfare::Traffic; 24],
    boulevard: [[f32; 4]; crate::thoroughfare::MAX_LAMPS],
    burning: [[f32; 4]; CAST / 4],
    clocks: [[f32; 4]; (CAST + VISITORS) / 2],
    tears: [[Vec4; 3]; CAST],
    practicals: [practicals::Light; 4],
    contact: Vec4,
    spots: [practicals::Spot; practicals::SPOTS],
    before: Mat4,
    jitter: Vec4,
    collar: Vec4,
    shoulder: Vec4,
    mood: Vec4,
    storm: crate::precipitation::storm::StormFrame,
}

fn init(d: &gpu::Device, label: &str, usage: Use, bytes: &[u8]) -> gpu::Buffer {
    d.create_buffer_init(&gpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytes,
        usage,
    })
}
fn storage(d: &gpu::Device, label: &str, usage: Use, size: u64) -> gpu::Buffer {
    d.create_buffer(&gpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: usage | Use::COPY_DST,
        mapped_at_creation: false,
    })
}
fn target(d: &gpu::Device, w: u32, h: u32, format: gpu::TextureFormat, usage: Tex) -> gpu::Texture {
    d.create_texture(&gpu::TextureDescriptor {
        label: Some("Framebuffer"),
        size: gpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        dimension: gpu::TextureDimension::D2,
        mip_level_count: 1,
        sample_count: 1,
        format,
        usage: usage | Tex::RENDER_ATTACHMENT,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}
fn attachment(view: &gpu::TextureView) -> Option<gpu::RenderPassColorAttachment<'_>> {
    Some(gpu::RenderPassColorAttachment {
        view,
        resolve_target: None,
        depth_slice: None,
        ops: gpu::Operations {
            load: gpu::LoadOp::Clear(gpu::Color::BLACK),
            store: gpu::StoreOp::Store,
        },
    })
}

const SHADOW_SIZE: u32 = 2048;
/// Every actor's bones. The skin buffer holds the last frame's after these.
const PALETTES: u64 = ((CAST + VISITORS) * PALETTE * size_of::<Mat4>()) as u64;
struct CastPart {
    full: Range<u32>,
    mid: Range<u32>,
    lod: Range<u32>,
    far: Range<u32>,
    material: gpu::BindGroup,
    joints: venue::Joints,
    finish: Finish,
    kind: reflections::SkinKind,
    minor: bool,
    solid_opaque: bool,
}

/// Where the points of the bride's veil start in the same buffer.
const VEIL: u64 = 2 * PALETTES;
struct Model {
    head: Head,
    joints: venue::Joints,
    grain_joints: venue::Joints,
    strike_mesh: StrikeMesh,
    seams: crate::fire::Seams,
    samples: gpu::Buffer,
    surface: Vec<crate::wardrobe::SkinVertex>,
    vertices: gpu::Buffer,
    indices: gpu::Buffer,
    mid_indices: gpu::Buffer,
    mid_count: u32,
    lod_indices: gpu::Buffer,
    lod_count: u32,
    far_indices: gpu::Buffer,
    far_count: u32,
    parts: Vec<CastPart>,
    limbs: Vec<rays::Limb>,
    outfit: Option<Outfit>,
}

/// Street clothes over the same bones as the body.
struct Outfit {
    vertices: gpu::Buffer,
    /// Near and far, with where each piece is in them.
    shapes: [(gpu::Buffer, [Range<u32>; PIECES]); 2],
    hides: Hides,
    joints: venue::Joints,
    material: gpu::BindGroup,
}
impl Outfit {
    fn draw(&self, r: &mut gpu::RenderPass, id: usize, worn: [bool; PIECES], far: bool) {
        let (indices, pieces) = &self.shapes[usize::from(far)];
        r.set_vertex_buffer(0, self.vertices.slice(..));
        r.set_index_buffer(indices.slice(..), gpu::IndexFormat::Uint16);
        for (piece, _) in pieces.iter().zip(worn).filter(|(_, on)| *on) {
            r.draw_indexed(piece.clone(), 0, id as u32..id as u32 + 1);
        }
    }
}

/// How a part of a person covers what is behind it.
#[derive(Clone, Copy, PartialEq)]
enum Finish {
    Solid,
    /// Locks have a solid core and edges that blend.
    Frayed,
    /// Brows and lashes only blend.
    Soft,
}

/// How far the glass has come loose from reality. 1 on a quiet evening in the
/// waking world, more with every dream below it, and a surge while the Architect
/// rewrites the room, on the way down or up, and when the dreamer turns on you.
fn dispersion(depth: f32, upheaval: f32, tension: f32) -> f32 {
    let hunted = ((tension - 0.3) / 0.6).clamp(0., 1.);
    1. + 0.45 * depth + 2. * upheaval.clamp(0., 1.) + 0.9 * hunted * hunted * (3. - 2. * hunted)
}

/// Triangles to draw for a head of hair at a distance. Its locks are stored in
/// no order, so the first few cover it evenly. `lock` in people.wgsl widens
/// those that remain by the same rule.
fn thin(hair: &Range<u32>, distance: f32) -> Range<u32> {
    let share = (1.8 / distance.max(1e-4)).powf(1.25).clamp(0.12, 1.);
    let triangles = hair.len() as f32 / 3. * share;
    hair.start..hair.start + 3 * triangles as u32
}

// Keep the fast path opt-in. The other shader also supports flame volumes,
// plume cutouts, street trim and landscape foliage. building() selects a
// finish from either the instance or its mesh, so check both at upload.
fn covered_finish(style: f32) -> bool {
    style >= 0.
        && style.fract() == 0.
        && matches!(
            style as u32,
            0..=19 | 34 | 40..=48 | 50..=59 | 62..=65 | 72..=79 | 86 | 89..=92 | 100..=130 | 140..=157 | 159 | 160 | 198..=199
        )
}

// building() uses vertex finish IDs for painted instances. Their w slot
// holds the requested glow (often -1 to inherit), except a cutout override.
fn covered_instance([kind, _, _, style]: [f32; 4]) -> bool {
    if kind == -2. || kind == -3. {
        style != 60.
    } else {
        covered_finish(style)
    }
}

fn core_finish(style: f32) -> bool {
    style >= 0.
        && style.fract() == 0.
        && matches!(style as u32, 0..=8 | 10 | 12..=19 | 40..=48 | 50..=56)
}

fn arch_finish(style: f32) -> bool {
    style >= 0.
        && style.fract() == 0.
        && matches!(style as u32, 0 | 2 | 4 | 5 | 7 | 8 | 10 | 12..=19)
}

fn core_instance([kind, _, _, style]: [f32; 4], motion: [f32; 4]) -> bool {
    // Sweep and waterwheel motion can replace a finish in building().
    if matches!(motion[3], -1. | -2. | -7.) {
        return false;
    }
    if kind < 0. {
        style != 35. && style != 60. && style != 72. && style != 86.
    } else {
        core_finish(style)
    }
}

fn instance_may_floor([kind, _, _, style]: [f32; 4], mesh_has_floor: bool) -> bool {
    if kind < 0. {
        mesh_has_floor
    } else {
        style == 1.
    }
}

// clear_finish() in glass.wgsl, by mesh finish ID.
fn clear_finish(style: f32) -> bool {
    matches!(style, 154. | 156.)
}

// water_finish() in fountain.wgsl, by mesh finish ID.
fn water_finish(style: f32) -> bool {
    matches!(style, 115. | 116. | 117. | 120. | 153.)
}

// A stock chair and a custom design can both be "wood". Exclude the
// crafted_finish() percentages in scenery/src/material.wgsl, with plenty of
// room for rounding. Water and lead crystal have their own shaders, and glass optics
// and vehicle paint keep the full one.
fn stock_finish([rough, metal, _, style]: [f32; 4]) -> bool {
    if style.fract() != 0.
        || !matches!(
            style as u32,
            100..=114 | 118..=125 | 140..=144 | 146..=152 | 155 | 157
        )
    {
        return false;
    }
    let [r, m] = [rough * 100., metal * 100.];
    if !(r > 0.
        && r <= 100.
        && (0. ..=100.).contains(&m)
        && (r - r.round()).abs() < 0.1
        && (m - m.round()).abs() < 0.1)
    {
        return false;
    }
    !matches!(
        (style as u32, r.round() as u32, m.round() as u32),
        (100, 22, 0)
            | (100, 74, 1)
            | (101, 39, 4)
            | (102, 68, 0)
            | (103, 72 | 73, 0)
            | (105, 4 | 6, 15)
            | (106, 25, 81)
            | (106, 23, 79)
            | (109, 4, 0)
            | (110, 78, 0)
            | (111, 48, 11)
            | (113, 61, 0)
            | (121, 48, 3)
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MeshFinish {
    Fallback,
    Covered,
    Room {
        floor: bool,
        pure_floor: bool,
        arch: bool,
    },
    Furnishing,
    Carpet,
    Crystal,
    GlassPane,
    Tableware,
    Water,
    Optical,
}

impl MeshFinish {
    fn core(self, key: Shape, i: &geometry::Instance) -> bool {
        match self {
            Self::Room { .. } => core_instance(i.params, i.motion),
            Self::Furnishing
            | Self::Carpet
            | Self::Crystal
            | Self::GlassPane
            | Self::Tableware
            | Self::Water => {
                // Flowers inherit a stock finish and only dye it.
                matches!(key, Shape::Recipe(..) | Shape::Setting(..) | Shape::Flora(_))
                    && i.params == geometry::WHITE.1
                    && i.motion == [0.; 4]
            }
            _ => false,
        }
    }

    fn opaque_tier(self, key: Shape, i: &geometry::Instance) -> DrawTier {
        if self == Self::Fallback || !covered_instance(i.params) {
            return DrawTier::Fallback;
        }
        if !self.core(key, i) {
            return DrawTier::Covered;
        }
        match self {
            Self::Carpet => DrawTier::CoreCarpet,
            Self::Furnishing | Self::Crystal | Self::GlassPane => DrawTier::CoreWall,
            Self::Room {
                floor,
                pure_floor,
                arch,
            } => {
                if i.params[0] >= 0. {
                    let s = i.params[3];
                    if s == 1. {
                        DrawTier::CoreFloor
                    } else if arch_finish(s) {
                        DrawTier::CoreArch
                    } else {
                        DrawTier::CoreWall
                    }
                } else if pure_floor {
                    DrawTier::CoreFloor
                } else if floor {
                    DrawTier::Covered
                } else if arch {
                    DrawTier::CoreArch
                } else {
                    DrawTier::CoreWall
                }
            }
            _ => DrawTier::Covered,
        }
    }

    fn alpha(self, key: Shape, i: &geometry::Instance) -> AlphaTier {
        if matches!(self, Self::Room { .. })
            && i.params[0] >= 0.
            && !(i.motion[3] == -1. && matches!(i.motion[2], 62. | 91.))
        {
            match i.params[3].round_ties_even() as i32 {
                31 => return AlphaTier::Flame,
                32 => return AlphaTier::Scorch,
                185 if i.motion[3] < -0.5 => return AlphaTier::FireSmoke,
                49 | 190..=193 => return AlphaTier::SurfaceFire,
                _ => {}
            }
        }
        if self == Self::Optical
            && i.params == geometry::WHITE.1
            && !matches!(i.motion[3], -1. | -2. | -7.)
        {
            AlphaTier::Optical
        } else if self == Self::Crystal && self.core(key, i) {
            AlphaTier::Crystal
        } else if self == Self::GlassPane && self.core(key, i) {
            AlphaTier::Pane
        } else if self == Self::Tableware && self.core(key, i) {
            AlphaTier::Tableware
        } else if self == Self::Water && self.core(key, i) {
            AlphaTier::Water
        } else if self == Self::Carpet {
            AlphaTier::Full
        } else if self.core(key, i) && !self.floor(i.params) {
            if matches!(self, Self::Room { .. }) && i.params[0] >= 0. {
                if i.params[3] == 6. {
                    return AlphaTier::Shadow;
                }
                if i.params[3] == 0. {
                    return AlphaTier::Pane;
                }
            }
            AlphaTier::Core
        } else {
            AlphaTier::Full
        }
    }

    fn floor(self, params: [f32; 4]) -> bool {
        instance_may_floor(params, matches!(self, Self::Room { floor: true, .. }))
    }
}

// The finish and its percentages are interpolated. A triangle between two
// acceptable endpoints could cross a cutout ID or a crafted finish. Check
// each triangle once, reusing the classification for each flat material.
fn classify_mesh(mesh: &Mesh) -> MeshFinish {
    let mut core = true;
    let mut floor = false;
    let mut pure_floor = true;
    let mut arch = true;
    let mut furnishing = true;
    let mut any_carpet = false;
    let mut all_carpet_family = true;
    let mut all_crystal = true;
    let mut all_glass_pane = true;
    let mut any_clear = false;
    let mut optical = true;
    let mut water = true;
    let mut previous = None;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| &mesh.vertices[i as usize].params);
        let style = a[3];
        if style != b[3] || style != c[3] || !covered_finish(style) {
            return MeshFinish::Fallback;
        }
        if core {
            core = core_finish(style);
            floor |= style == 1.;
            pure_floor &= style == 1.;
            arch &= arch_finish(style);
        }
        optical &= (126.0..=130.0).contains(&style);
        water &= water_finish(style);
        if furnishing {
            furnishing = style >= 100.
                && a == b
                && a == c
                && (previous == Some(a) || stock_finish(*a) || clear_finish(style));
            previous = Some(a);
            if furnishing {
                let s = style as u32;
                any_clear |= clear_finish(style);
                any_carpet |= s == 107 || s == 108;
                all_carpet_family &= s == 102 || s == 107 || s == 108;
                all_crystal &= s == 122;
                all_glass_pane &= s == 105 && a[0] < 0.30 && a[1] > 0.15;
            }
        }
    }
    if core {
        MeshFinish::Room {
            floor,
            pure_floor,
            arch,
        }
    } else if optical {
        MeshFinish::Optical
    } else if water {
        MeshFinish::Water
    } else if furnishing {
        if any_clear && !any_carpet {
            MeshFinish::Tableware
        } else if any_carpet {
            if all_carpet_family {
                MeshFinish::Carpet
            } else {
                MeshFinish::Covered
            }
        } else if all_crystal {
            MeshFinish::Crystal
        } else if all_glass_pane {
            MeshFinish::GlassPane
        } else {
            MeshFinish::Furnishing
        }
    } else {
        MeshFinish::Covered
    }
}

#[cfg(test)]
fn covered_mesh(mesh: &Mesh) -> bool {
    classify_mesh(mesh) != MeshFinish::Fallback
}

#[cfg(test)]
fn core_mesh(mesh: &Mesh) -> (bool, bool) {
    match classify_mesh(mesh) {
        MeshFinish::Room { floor, .. } => (true, floor),
        _ => (false, false),
    }
}

#[test]
fn depth_coverage_requires_known_solid_finishes() {
    assert!(covered_instance([-2., 0., 0., -1.]));
    assert!(covered_instance([-3., 1., 0., 0.38]));
    assert!(!covered_instance([-2., 1., 0., 60.]));
    assert!(!covered_instance([0., 0., 0., 49.]));
    for style in [0., 1., 13., 19., 34., 48., 72., 86., 100., 123., 144.] {
        assert!(covered_finish(style));
    }
    for style in [-1., f32::NAN, 10.5, 200.] {
        assert!(!covered_finish(style));
    }
    for id in [31, 33, 35, 36, 37, 49, 60, 61, 83, 85, 95, 185, 187, 189] {
        assert!(!covered_finish(id as f32));
    }
    let mut mesh = Mesh {
        vertices: vec![geometry::Vertex::zeroed(); 3],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    assert!(covered_mesh(&mesh));
    mesh.vertices[2].params[3] = 40.;
    assert!(!covered_mesh(&mesh));
}

#[test]
fn core_shader_classifier_handles_mixed_special_materials_and_motion_overrides() {
    let neutral = [0.; 4];
    for style in [
        0., 1., 2., 3., 4., 5., 6., 7., 8., 10., 12., 13., 19., 40., 48., 50., 56.,
    ] {
        assert!(core_finish(style), "expected core finish {style}");
        assert!(core_instance([0.4, 0., 0., style], neutral));
    }
    // Special, crafted, cutout, and non-integer styles must stay off the core shader.
    for style in [
        -1.,
        f32::NAN,
        1.5,
        9.,
        11.,
        31.,
        34.,
        35.,
        49.,
        57.,
        58.,
        59.,
        60.,
        62.,
        72.,
        86.,
        91.,
        100.,
        123.,
        140.,
        145.,
        300.,
    ] {
        assert!(!core_finish(style), "unexpected core finish {style}");
        assert!(!core_instance([0.4, 0., 0., style], neutral));
    }
    // Inherited-finish instances (params.x < 0) stay core unless overridden by special styles.
    assert!(core_instance([-2., 0., 0., -1.], neutral));
    assert!(core_instance([-3., 0.5, 0., 0.2], neutral));
    for special in [35., 60., 72., 86.] {
        assert!(!core_instance([-2., 0., 0., special], neutral));
    }
    // Motion overrides: strata/palais (-1) and held tools (-7) must use full shader.
    assert!(!core_instance([0.4, 0., 0., 0.], [1., 1., 62., -1.]));
    assert!(!core_instance([0.4, 0., 0., 0.], [1., 0., 91., -1.]));
    assert!(!core_instance([0.4, 0., 0., 0.], [0., 0., 0., -2.]));
    assert!(!core_instance([0.4, 0., 0., 0.], [0., 0., 0., -7.]));
    // Floor detection respects both vertex and instance style=1 overrides.
    assert!(instance_may_floor([0.2, 0., 0., 1.], false));
    assert!(!instance_may_floor([0.2, 0., 0., 2.], true));
    assert!(instance_may_floor([-2., 0., 0., -1.], true));
    assert!(!instance_may_floor([-2., 0., 0., -1.], false));
    // Mixed triangle vertex styles fail core_mesh to prevent interpolation across styles.
    let mut mesh = Mesh {
        vertices: vec![geometry::Vertex::zeroed(); 3],
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    assert_eq!(core_mesh(&mesh), (true, false));
    for v in &mut mesh.vertices {
        v.params[3] = 1.;
    }
    assert_eq!(core_mesh(&mesh), (true, true));
    mesh.vertices[2].params[3] = 2.;
    assert_eq!(core_mesh(&mesh), (false, false));
    // Non-core covered style (e.g. style 100 craft) stays covered=true, core=false, has_floor=false.
    for v in &mut mesh.vertices {
        v.params[3] = 100.;
    }
    assert_eq!(classify_mesh(&mesh), MeshFinish::Covered);
    // Uncovered cutout style (e.g. style 60 foliage) short-circuits immediately.
    for v in &mut mesh.vertices {
        v.params[3] = 60.;
    }
    assert_eq!(classify_mesh(&mesh), MeshFinish::Fallback);
}

#[test]
fn stock_furniture_keeps_crafted_finishes_and_special_surfaces_on_the_full_shader() {
    for (id, rough, metal) in [
        (0, 22, 0),
        (0, 74, 1),
        (1, 39, 4),
        (2, 68, 0),
        (3, 72, 0),
        (3, 73, 0),
        (5, 4, 15),
        (5, 6, 15),
        (6, 25, 81),
        (6, 23, 79),
        (9, 4, 0),
        (10, 78, 0),
        (11, 48, 11),
        (13, 61, 0),
        (21, 48, 3),
        (26, 9, 6),
        (31, 82, 0),
    ] {
        let params = [
            rough as f32 / 100.,
            metal as f32 / 100.,
            0.,
            (100 + id) as f32,
        ];
        assert!(!stock_finish(params), "{params:?}");
    }
    for style in [99., 101.5, 115., 116., 117., 126., 129., 145., f32::NAN] {
        assert!(!stock_finish([0.51, 0.05, 0., style]));
    }
    for style in [123., 124., 125., 140., 141., 142., 143., 144.] {
        assert!(stock_finish([0.51, 0.05, 0., style]));
    }
    for rough in [0.3849, 0.395, -0.1, f32::NAN] {
        assert!(!stock_finish([rough, 0.04, 0., 101.]));
    }

    let mut batch = Batch::default();
    batch.asset("chair", 17, Mat4::IDENTITY).unwrap();
    batch.setting(dream_scenery::TablePart::Plate, Mat4::IDENTITY);
    assert_eq!(batch.opaque.len(), 2);
    for (&key, rows) in &batch.opaque {
        let mesh = Mesh::make(key, &batch);
        let finish = classify_mesh(&mesh);
        let mut row = rows[0];
        assert!(finish.core(key, &row), "{key:?}");
        assert!(!finish.core(Shape::Craft(0, false), &row));
        assert!(!finish.core(Shape::Moving(0, 0, false), &row));
        row.params = [-2., 0.39, 0.04, -1.];
        assert!(!finish.core(key, &row));
        row.params = geometry::WHITE.1;
        row.motion[3] = -1.;
        assert!(!finish.core(key, &row));
    }
}

// One finish left out of `covered_finish` takes its whole mesh out of the depth
// pass, and everything under it loses its traced light.
#[test]
fn everything_solid_on_a_laid_table_reaches_the_depth_pass() {
    use dream_scenery::{Flora, TablePart, table_items};
    let mut batch = Batch::default();
    for seed in 0..12 {
        batch.asset("table", seed, Mat4::IDENTITY).unwrap();
        batch.setting(TablePart::Base(seed), Mat4::IDENTITY);
        for item in table_items(seed) {
            batch.setting(item.part, Mat4::IDENTITY);
        }
    }
    for kind in [Flora::Handle, Flora::Tail(0), Flora::Fallen(0)] {
        batch.put(Shape::Flora(kind), Mat4::IDENTITY, geometry::WHITE);
    }
    assert!(batch.opaque.len() > 30);
    for &key in batch.opaque.keys() {
        let mesh = Mesh::make(key, &batch);
        let left_out = mesh.vertices.iter().map(|v| v.params[3]);
        let left_out = left_out.filter(|&s| !covered_finish(s)).map(|s| s as u32);
        let left_out: std::collections::BTreeSet<_> = left_out.collect();
        assert!(covered_mesh(&mesh), "{key:?} has finishes {left_out:?}");
    }
}

#[test]
fn stock_furniture_does_not_interpolate_through_a_crafted_finish() {
    let mut mesh = Mesh {
        vertices: vec![geometry::Vertex::zeroed(); 6],
        indices: (0..6).collect(),
        ..Default::default()
    };
    for v in &mut mesh.vertices {
        v.params = [0.38, 0.04, 0., 101.];
    }
    assert_eq!(classify_mesh(&mesh), MeshFinish::Furnishing);
    // 38% and 40% are ordinary, but the 39% walnut in between is worked.
    mesh.vertices[4].params[0] = 0.40;
    assert_eq!(classify_mesh(&mesh), MeshFinish::Covered);
    for v in &mut mesh.vertices[3..] {
        v.params[0] = 0.39;
    }
    assert_eq!(classify_mesh(&mesh), MeshFinish::Covered);
}

#[test]
fn optical_alpha_requires_a_uniform_material_family_and_inherited_finish() {
    let mut mesh = Mesh {
        vertices: vec![geometry::Vertex::zeroed(); 6],
        indices: (0..6).collect(),
        ..Default::default()
    };
    let key = Shape::Moving(1, 0, true);
    let mut row = geometry::Instance {
        transform: Mat4::IDENTITY,
        tint: geometry::WHITE.0,
        params: geometry::WHITE.1,
        motion: [0.; 4],
    };
    for v in &mut mesh.vertices {
        v.params = [0.09, 0.06, 0., 126.];
    }
    for style in 126..=130 {
        for v in &mut mesh.vertices[3..] {
            v.params[3] = style as f32;
        }
        assert_eq!(classify_mesh(&mesh).alpha(key, &row), AlphaTier::Optical);
    }
    let finish = classify_mesh(&mesh);
    row.motion[3] = -3.; // A flex joint changes position but keeps the finish.
    assert_eq!(finish.alpha(key, &row), AlphaTier::Optical);
    for motion in [-1., -2., -7.] {
        row.motion[3] = motion;
        assert_eq!(finish.alpha(key, &row), AlphaTier::Full);
    }
    row.motion = [0.; 4];
    for params in [[-2., 0.8, 0., -1.], [0.24, 0.2, 0., 60.]] {
        row.params = params;
        assert_eq!(finish.alpha(key, &row), AlphaTier::Full);
    }
    row.params = geometry::WHITE.1;
    mesh.vertices[5].params[3] = 127.; // Interpolating a different ID within a triangle.
    assert_eq!(classify_mesh(&mesh).alpha(key, &row), AlphaTier::Full);
    for v in &mut mesh.vertices[3..] {
        v.params[3] = 106.;
    }
    assert_eq!(classify_mesh(&mesh).alpha(key, &row), AlphaTier::Full);
}

#[test]
fn laid_tables_and_water_have_their_own_shaders_until_something_moves_them() {
    let tier = |styles: [f32; 2], motion: f32| {
        let mut mesh = Mesh {
            vertices: vec![geometry::Vertex::zeroed(); 6],
            indices: (0..6).collect(),
            ..Default::default()
        };
        for (i, v) in mesh.vertices.iter_mut().enumerate() {
            v.params = [0.62, 0., 0., styles[i / 3]];
        }
        let row = geometry::Instance {
            transform: Mat4::IDENTITY,
            tint: geometry::WHITE.0,
            params: geometry::WHITE.1,
            motion: [0., 0., 0., motion],
        };
        classify_mesh(&mesh).alpha(Shape::Recipe("table", 0, 0, true), &row)
    };
    assert_eq!(tier([154., 156.], 0.), AlphaTier::Tableware);
    assert_eq!(tier([100., 154.], 0.), AlphaTier::Tableware);
    assert_eq!(tier([115., 117.], 0.), AlphaTier::Water);
    // Glass beside water, a carpet, or a finish that only the full shader knows.
    for odd in [115., 107., 126.] {
        assert_eq!(tier([154., odd], 0.), AlphaTier::Full);
    }
    for held in [154., 115.] {
        assert_eq!(tier([held; 2], -7.), AlphaTier::Full);
    }
}

struct PreparedGeometry {
    finish: MeshFinish,
    mesh: Mesh,
    lod_indices: Option<Vec<u32>>,
    pieces: venue::Pieces,
    design: Option<Box<practicals::Design>>,
    scene: bool,
}
fn cluster_opaque_triangles(mesh: &mut Mesh) {
    let tris = mesh.indices.as_chunks::<3>().0;
    if tris.len() < 12_000 {
        return;
    }
    let mut tagged = Vec::with_capacity(tris.len());
    for &tri in tris {
        let p0 = Vec3::from_array(mesh.vertices[tri[0] as usize].position);
        let p1 = Vec3::from_array(mesh.vertices[tri[1] as usize].position);
        let p2 = Vec3::from_array(mesh.vertices[tri[2] as usize].position);
        let c = (p0 + p1 + p2) * (1. / 3.);
        let max_y = p0.y.max(p1.y).max(p2.y);
        let hi_band = u8::from(max_y > 4.35);
        tagged.push((
            (
                hi_band,
                (c.x / 2.5).floor() as i32,
                (c.z / 2.5).floor() as i32,
                (c.y / 2.5).floor() as i32,
            ),
            tri,
        ));
    }
    tagged.sort_by_key(|&(k, _)| k);
    mesh.indices.clear();
    for (_, tri) in tagged {
        mesh.indices.extend_from_slice(&tri);
    }
}

impl PreparedGeometry {
    fn build(
        mut mesh: Mesh,
        source: Option<&dream_scenery::Asset>,
        is_design: bool,
        design_row: Option<geometry::Instance>,
        trace_transfer: bool,
        scene: bool,
        alpha: bool,
    ) -> Self {
        if is_design && let Some(asset) = source {
            crevice::pack(asset, &mut mesh);
        }
        if trace_transfer {
            horizon::transfer::trace(&mut mesh.vertices);
        }
        if scene && !alpha && mesh.coarse.is_empty() && mesh.indices.len() >= 3 * 12_000 {
            cluster_opaque_triangles(&mut mesh);
        }
        let finish = if scene {
            classify_mesh(&mesh)
        } else {
            MeshFinish::Fallback
        };
        let pieces = if scene {
            venue::Pieces::new(&mesh)
        } else {
            Default::default()
        };
        if scene
            && mesh.coarse.is_empty()
            && pieces.is_rigid()
            && pieces.max_extent() <= 4.5
            && mesh.indices.len() >= 4_500
        {
            let (feature, auto) =
                reflections::simplify_mesh_stand_ins(&mesh.vertices, &mesh.indices);
            if !auto.is_empty() {
                mesh.coarse = auto;
                mesh.feature = feature;
            }
        }
        let lod_indices = if scene && pieces.is_rigid() && pieces.is_compact_prop() {
            reflections::simplify_mesh(&mesh.vertices, &mesh.indices, 0.028)
        } else {
            None
        };
        if scene && !alpha {
            let stride = venue::Pieces::stride(mesh.indices.len() as u32) as usize;
            mesh.indices.chunks_mut(stride).for_each(reuse::order);
            for stand_in in &mut mesh.coarse {
                reuse::order(stand_in);
            }
        }
        Self {
            finish,
            design: if is_design {
                Some(Box::new(practicals::Design::from_asset(
                    source.expect("design source"),
                    design_row.as_ref().expect("design row"),
                )))
            } else {
                None
            },
            pieces,
            lod_indices,
            mesh,
            scene,
        }
    }
    fn upload(self, d: &gpu::Device) -> Geometry {
        // Stand-ins follow the full mesh, so 0..n is always the whole detail.
        let n = self.mesh.indices.len() as u32;
        // Horizon meshes never enter the ray-tracing TLAS.
        let ray_use = if self.scene {
            rays::input(d)
        } else {
            Use::empty()
        };
        let facets = if ray_use.is_empty() {
            vec![]
        } else {
            rays::facets(&self.mesh)
        };
        let mut indices = self.mesh.indices;
        let coarse = self.mesh.coarse.iter().map(|level| {
            let start = indices.len() as u32;
            indices.extend(level);
            start..indices.len() as u32
        });
        let stand_ins = venue::StandIns {
            feature: self.mesh.feature,
            levels: coarse.collect(),
        };
        let compact = compact_indices(self.mesh.vertices.len(), &indices);
        let (elements, index_format) = match compact.as_deref() {
            Some(ids) => (cast_slice(ids), gpu::IndexFormat::Uint16),
            None => (cast_slice(&indices), gpu::IndexFormat::Uint32),
        };
        let lod = self.lod_indices.map(|ids| {
            let compact_lod = compact_indices(self.mesh.vertices.len(), &ids);
            let (bytes, fmt) = match compact_lod.as_deref() {
                Some(c) => (cast_slice(c), gpu::IndexFormat::Uint16),
                None => (cast_slice(&ids), gpu::IndexFormat::Uint32),
            };
            (
                init(d, "Reflection LOD elements", Use::INDEX, bytes),
                fmt,
                ids.len() as u32,
            )
        });
        Geometry {
            finish: self.finish,
            facets,
            body: None,
            v: init(
                d,
                "Geometry",
                Use::VERTEX | ray_use,
                cast_slice(&self.mesh.vertices),
            ),
            i: init(d, "Elements", Use::INDEX | ray_use, elements),
            index_format,
            n,
            lod,
            design: self.design,
            pieces: self.pieces,
            stand_ins,
        }
    }
}

// Triangle lists can use the full u16 range. Draw ranges count indices,
// so switching formats never changes the offsets used for culling.
fn compact_indices(vertex_count: usize, indices: &[u32]) -> Option<Vec<u16>> {
    if vertex_count > usize::from(u16::MAX) + 1 {
        return None;
    }
    let mut compact = Vec::with_capacity(indices.len());
    for &index in indices {
        compact.push(u16::try_from(index).ok()?);
    }
    Some(compact)
}

struct Geometry {
    finish: MeshFinish,
    v: gpu::Buffer,
    i: gpu::Buffer,
    index_format: gpu::IndexFormat,
    n: u32,
    lod: Option<(gpu::Buffer, gpu::IndexFormat, u32)>,
    pieces: venue::Pieces,
    stand_ins: venue::StandIns,
    design: Option<Box<practicals::Design>>,
    facets: Vec<rays::Facet>,
    body: Option<rays::Body>,
}
impl Geometry {
    fn new(d: &gpu::Device, key: Shape, batch: &Batch, scene: bool) -> Self {
        let mesh = Mesh::make(key, batch);
        assert!(!mesh.indices.is_empty(), "{key:?} has no geometry");
        let is_design = batch.designs.contains(&key);
        let source = is_design.then(|| batch.source(key)).flatten();
        let design_row = is_design
            .then(|| {
                batch
                    .opaque
                    .get(&key)
                    .and_then(|v| v.iter().find(|i| live_instance(i)).or_else(|| v.first()))
                    .copied()
            })
            .flatten();
        let trace_transfer = matches!(key, Shape::Craft(_, false))
            && batch
                .opaque
                .get(&key)
                .and_then(|items| items.first())
                .is_some_and(|i| i.params[3] == 35.);
        let is_alpha = matches!(
            key,
            Shape::Setting(_, true)
                | Shape::Recipe(_, _, _, true)
                | Shape::Craft(_, true)
                | Shape::Moving(_, _, true)
        );
        PreparedGeometry::build(
            mesh,
            source.as_deref(),
            is_design,
            design_row,
            trace_transfer,
            scene,
            is_alpha,
        )
        .upload(d)
    }

    fn bind(&self, r: &mut gpu::RenderPass) {
        r.set_vertex_buffer(0, self.v.slice(..));
        r.set_index_buffer(self.i.slice(..), self.index_format);
    }

    fn clone_primitive(&self) -> Self {
        debug_assert!(self.design.is_none());
        Self {
            finish: self.finish,
            v: self.v.clone(),
            i: self.i.clone(),
            index_format: self.index_format,
            n: self.n,
            lod: None,
            pieces: Default::default(),
            stand_ins: Default::default(),
            design: None,
            facets: Vec::new(),
            body: None,
        }
    }
}

enum Casters {
    Room,
    Foreground,
    Designs,
}

// Moving meshes have stable mesh_id() identities, whereas their Batch::authored
// slot shifts whenever an earlier foreground emitter (e.g. spent brass or a
// toggled structure) appears or disappears. Cache GPU geometry by (id, alpha).
fn mesh_key(key: Shape) -> Shape {
    match key {
        Shape::Moving(id, _, alpha) => Shape::Moving(id, 0, alpha),
        other => other,
    }
}

fn retain_movers<T>(meshes: &mut BTreeMap<Shape, T>, foreground: &Batch, lens_focus: f32) {
    // An in-world photograph (lens_focus > 0) renders a single offscreen still
    // with hand: None; avoid evicting live handheld GPU meshes for one frame.
    if lens_focus > 0. {
        return;
    }
    meshes.retain(|k, _| {
        let Shape::Moving(id, _, alpha) = *k else {
            return true;
        };
        let map = if alpha {
            &foreground.alpha
        } else {
            &foreground.opaque
        };
        map.range(Shape::Moving(id, 0, false)..=Shape::Moving(id, usize::MAX, true))
            .any(|(fk, _)| matches!(*fk, Shape::Moving(fid, _, fa) if fid == id && fa == alpha))
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DrawTier {
    Fallback,
    Covered,
    CoreFloor,
    CoreArch,
    CoreCarpet,
    CoreWall,
}

// Indices into the colour pass pipeline array. Never reorder translucent draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlphaTier {
    Full,
    Core,
    Optical,
    Shadow,
    Pane,
    Crystal,
    Flame,
    Scorch,
    FireSmoke,
    SurfaceFire,
    Tableware,
    Water,
}

#[derive(Default)]
struct Instances {
    buffer: Option<gpu::Buffer>,
    scratch: Vec<geometry::Instance>,
    draws: Vec<(Shape, Range<u32>)>,
    draw_covered: Vec<bool>,
    draw_tier: Vec<DrawTier>,
    alpha_tier: Vec<AlphaTier>,
    alpha_start: usize,
    covered: bool,
    any_covered: bool,
    groups: Option<venue::Groups>,
}
pub(super) fn live_instance(inst: &geometry::Instance) -> bool {
    inst.transform != Mat4::ZERO && inst.transform.determinant() != 0.
}

impl Instances {
    fn scene() -> Self {
        Self {
            groups: Some(Default::default()),
            ..Default::default()
        }
    }
    fn upload(
        &mut self,
        d: &gpu::Device,
        q: &gpu::Queue,
        meshes: &mut BTreeMap<Shape, Geometry>,
        batch: &Batch,
    ) {
        self.scratch.clear();
        self.draws.clear();
        self.draw_covered.clear();
        self.draw_tier.clear();
        self.alpha_tier.clear();
        if let Some(groups) = &mut self.groups {
            groups.clear();
        }
        self.covered = self.groups.is_some();
        self.any_covered = false;
        let scene = self.groups.is_some();
        // Build multiple novel meshes (e.g. moving joint assemblies with
        // crevice::pack + practicals::Design) in parallel before GPU upload.
        let mut missing: Vec<(Shape, Shape)> = Vec::new();
        for map in [&batch.opaque, &batch.alpha] {
            for (&key, list) in map {
                if !list.iter().any(live_instance) {
                    continue;
                }
                let cache_key = mesh_key(key);
                if !meshes.contains_key(&cache_key)
                    && !missing.iter().any(|(ck, _)| *ck == cache_key)
                {
                    missing.push((cache_key, key));
                }
            }
        }
        if missing.len() > 1 {
            use rayon::prelude::*;
            // Keep Rc<Asset> on the main thread; share only immutable &Asset
            // slices across rayon workers for parallel crevice::pack / Design / Pieces.
            let sources: Vec<Option<std::rc::Rc<dream_scenery::Asset>>> = missing
                .iter()
                .map(|&(_, key)| {
                    batch
                        .designs
                        .contains(&key)
                        .then(|| batch.source(key))
                        .flatten()
                })
                .collect();
            let jobs: Vec<_> = missing
                .iter()
                .zip(&sources)
                .map(|(&(cache_key, key), source)| {
                    let mesh = Mesh::make(key, batch);
                    assert!(!mesh.indices.is_empty(), "{key:?} has no geometry");
                    let is_design = batch.designs.contains(&key);
                    let design_row = is_design
                        .then(|| {
                            batch
                                .opaque
                                .get(&key)
                                .and_then(|v| {
                                    v.iter().find(|i| live_instance(i)).or_else(|| v.first())
                                })
                                .copied()
                        })
                        .flatten();
                    let trace_transfer = matches!(key, Shape::Craft(_, false))
                        && batch
                            .opaque
                            .get(&key)
                            .and_then(|items| items.first())
                            .is_some_and(|i| i.params[3] == 35.);
                    let is_alpha = matches!(
                        key,
                        Shape::Setting(_, true)
                            | Shape::Recipe(_, _, _, true)
                            | Shape::Craft(_, true)
                            | Shape::Moving(_, _, true)
                    );
                    (
                        cache_key,
                        mesh,
                        source.as_deref(),
                        is_design,
                        design_row,
                        trace_transfer,
                        is_alpha,
                    )
                })
                .collect();
            let built: Vec<(Shape, PreparedGeometry)> = jobs
                .into_par_iter()
                .map(
                    |(
                        cache_key,
                        mesh,
                        source,
                        is_design,
                        design_row,
                        trace_transfer,
                        is_alpha,
                    )| {
                        (
                            cache_key,
                            PreparedGeometry::build(
                                mesh,
                                source,
                                is_design,
                                design_row,
                                trace_transfer,
                                scene,
                                is_alpha,
                            ),
                        )
                    },
                )
                .collect();
            for (cache_key, prep) in built {
                meshes.insert(cache_key, prep.upload(d));
            }
        } else if let Some((cache_key, key)) = missing.pop() {
            meshes.insert(cache_key, Geometry::new(d, key, batch, scene));
        }
        for (opaque, map) in [(true, &batch.opaque), (false, &batch.alpha)] {
            for (&key, list) in map {
                let start = self.scratch.len() as u32;
                for &inst in list {
                    if live_instance(&inst) {
                        self.scratch.push(inst);
                    }
                }
                let end = self.scratch.len() as u32;
                if start == end {
                    continue;
                }
                // Spatially cluster opaque flora instances so neighboring sprigs
                // select the same stand-in LOD level and batch into fewer draws.
                if opaque && matches!(key, Shape::Flora(_)) && end - start > 1 {
                    self.scratch[start as usize..end as usize].sort_by_key(|i| {
                        let p = i.transform.w_axis;
                        (
                            (p.x * 0.5).floor() as i32,
                            (p.z * 0.5).floor() as i32,
                            (p.y * 0.5).floor() as i32,
                        )
                    });
                }
                let cache_key = mesh_key(key);
                let mesh = meshes
                    .entry(cache_key)
                    .or_insert_with(|| Geometry::new(d, key, batch, self.groups.is_some()));
                if mesh.design.is_none() && batch.designs.contains(&key) {
                    mesh.design = Some(Box::new(practicals::Design::new(batch, key)));
                }
                if let Some(groups) = &mut self.groups {
                    if opaque {
                        let tier_of = |i: &geometry::Instance| mesh.finish.opaque_tier(key, i);
                        // Preserve exact authored draw order (required for LessEqual coplanar ties)
                        // with zero allocations by splitting mixed shapes into contiguous tier runs.
                        let mut cur = start as usize;
                        while cur < end as usize {
                            let tier = tier_of(&self.scratch[cur]);
                            let mut next = cur + 1;
                            while next < end as usize && tier_of(&self.scratch[next]) == tier {
                                next += 1;
                            }
                            let is_cov = tier != DrawTier::Fallback;
                            self.covered &= is_cov;
                            self.any_covered |= is_cov;
                            self.draw_covered.push(is_cov);
                            self.draw_tier.push(tier);
                            groups.add(key, mesh, &self.scratch[cur..next], cur as u32, true);
                            self.draws.push((cache_key, cur as u32..next as u32));
                            cur = next;
                        }
                    } else {
                        // Preserve exact alpha submission order by splitting only into contiguous runs.
                        let tier_of = |i: &geometry::Instance| mesh.finish.alpha(key, i);
                        let mut cur = start as usize;
                        while cur < end as usize {
                            let tier = tier_of(&self.scratch[cur]);
                            let mut next = cur + 1;
                            while next < end as usize && tier_of(&self.scratch[next]) == tier {
                                next += 1;
                            }
                            self.alpha_tier.push(tier);
                            groups.add(key, mesh, &self.scratch[cur..next], cur as u32, false);
                            self.draws.push((cache_key, cur as u32..next as u32));
                            cur = next;
                        }
                    }
                } else {
                    self.draws.push((cache_key, start..end));
                }
            }
            if opaque {
                self.alpha_start = self.draws.len();
            }
        }
        if self.scratch.is_empty() {
            return;
        }
        let data = cast_slice(&self.scratch);
        if self
            .buffer
            .as_ref()
            .is_none_or(|b| b.size() < data.len() as u64)
        {
            self.buffer = Some(storage(
                d,
                "Instances",
                Use::VERTEX,
                data.len().next_power_of_two() as u64,
            ));
        }
        q.write_buffer(self.buffer.as_ref().unwrap(), 0, data);
    }
    fn draw(
        &self,
        r: &mut gpu::RenderPass,
        meshes: &BTreeMap<Shape, Geometry>,
        casters: Casters,
        frustum: Option<&venue::Frustum>,
    ) {
        let calls = &self.draws[..self.alpha_start];
        if calls.is_empty() {
            return;
        }
        r.set_vertex_buffer(1, self.buffer.as_ref().unwrap().slice(..));
        for (index, (key, range)) in calls.iter().enumerate() {
            // Keep architectural roofs and chandeliers out of the direct light.
            let m = &meshes[key];
            if matches!(casters, Casters::Designs) && m.design.is_none() {
                continue;
            }
            if matches!(casters, Casters::Room)
                && m.design.is_none()
                && !matches!(
                    key,
                    Shape::Recipe(
                        "chair"
                            | "table"
                            | "tree"
                            | "fountain"
                            | "suitcase"
                            | "car"
                            | "candelabra"
                            | "camera"
                            | "bench"
                            | "stand"
                            | "planter",
                        ..
                    ) | Shape::Setting(..)
                )
            {
                continue;
            }
            if let (Some(groups), Some(view)) = (&self.groups, frustum) {
                let mut bound = false;
                // Petals and leaves are finer than a texel of these maps.
                let stand_in = m.stand_ins.levels.first().cloned();
                let mut coarse_rows: Option<Range<u32>> = None;
                groups.visible(index, view, |indices, rows| {
                    if !bound {
                        m.bind(r);
                        bound = true;
                    }
                    if let Some(coarse) = &stand_in {
                        if let Some(prev) = &mut coarse_rows {
                            if prev.end >= rows.start {
                                prev.end = prev.end.max(rows.end);
                                return;
                            }
                            r.draw_indexed(coarse.clone(), 0, prev.clone());
                        }
                        coarse_rows = Some(rows);
                    } else {
                        r.draw_indexed(indices, 0, rows);
                    }
                });
                if let (Some(coarse), Some(rows)) = (stand_in, coarse_rows) {
                    r.draw_indexed(coarse, 0, rows);
                }
            } else {
                m.bind(r);
                // Petals and leaves are finer than a texel of these maps.
                let indices = m.stand_ins.levels.first().cloned().unwrap_or(0..m.n);
                r.draw_indexed(indices, 0, range.clone());
            }
        }
    }
}

impl Frame {
    /// Reflect the whole camera (including roll), then clip at the actual
    /// surface. Using the main projection keeps both screen images registered.
    fn reflected(mut self, plane: Vec4, kind: f32, w: u32, h: u32) -> Self {
        let n = plane.truncate().extend(0.);
        let reflect = Mat4::IDENTITY
            - Mat4::from_cols(
                n * (2. * plane.x),
                n * (2. * plane.y),
                n * (2. * plane.z),
                n * (2. * plane.w),
            );
        self.vp *= reflect;
        self.inv = self.vp.inverse();
        self.eye_time = (reflect * self.eye_time.truncate().extend(1.))
            .truncate()
            .extend(self.eye_time.w);
        self.screen[0] = w as f32;
        self.screen[1] = h as f32;
        self.scene[2] = kind;
        self.clip = plane;
        self
    }
}

// Only one standing mirror is resolved at full fidelity. While composing
// a portrait reserve that pass for the silver in the shutter sightline.
// Otherwise pick the nearest visible glass and its actual tilt.
fn looking_glass(
    batch: &Batch,
    eye: glam::Vec3,
    vp: Mat4,
    preferred: Option<glam::Vec2>,
) -> Option<Vec4> {
    batch
        .opaque
        .iter()
        .chain(&batch.alpha)
        .filter(|(key, _)| matches!(key, Shape::Recipe("mirror", ..)))
        .flat_map(|(_, rows)| rows.iter())
        .filter(|row| live_instance(row))
        .filter_map(|row| {
            let m = row.transform;
            let pivot = m.transform_point3(glam::vec3(0., 1.19, 0.));
            let clip = vp * pivot.extend(1.);
            if clip.w < -1.4 || clip.x.abs() > clip.w + 1.4 || clip.y.abs() > clip.w + 2.15 {
                return None;
            }
            let n = m
                .transform_vector3(glam::vec3(0., 0.053f32.sin(), 0.053f32.cos()))
                .normalize_or_zero();
            if n == Vec3::ZERO {
                return None;
            }
            let plane = n.extend(-pivot.dot(n) - 0.012);
            let signed = plane.dot(eye.extend(1.));
            Some((
                if preferred
                    .is_some_and(|p| p.distance_squared(glam::vec2(pivot.x, pivot.z)) < 0.01)
                {
                    -1.
                } else {
                    pivot.distance_squared(eye)
                },
                if signed >= 0. { plane } else { -plane },
            ))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, v)| v)
}

#[derive(Clone, Copy)]
struct Negative {
    inverse: Mat4,
    eye: Vec3,
    layer: u32,
    seed: u32,
    clock: f32,
    serial: u32,
}
struct Capture {
    output: gpu::Texture,
    staging: gpu::Buffer,
    stride: u32,
}
struct Targets {
    temporal: temporal::Temporal,
    /// This frame's samples, before the history smooths them into `hdr`.
    fresh: gpu::TextureView,
    stride: gpu::TextureView,
    settle: [gpu::BindGroup; 2],
    settle_turn: usize,
    meter_out: gpu::BindGroup,
    read_at: f32,
    memory: gpu::TextureView,
    afterimage: gpu::BindGroup,
    samples: u32,
    history: afterimage::History,
    w: u32,
    h: u32,
    rw: u32,
    rh: u32,
    clamp_linear: gpu::Sampler,
    fallback: gpu::TextureView,
    hdr: gpu::TextureView,
    reflection: [gpu::TextureView; 3],
    floor_mip0: gpu::TextureView,
    floor_mips: Vec<(gpu::TextureView, gpu::BindGroup)>,
    portals: portals::Portals,
    reflection_depth: gpu::TextureView,
    waterline_depth: gpu::TextureView,
    glass: gpu::BindGroup,
    blank: gpu::BindGroup,
    depth: gpu::TextureView,
    post: gpu::BindGroup,
    optical: [gpu::BindGroup; 2],
    optical_halo: gpu::BindGroup,
    air: [gpu::BindGroup; VIEWS],
    diffusion: [gpu::TextureView; 4],
    air_depth: gpu::TextureView,
    glow_blur: gpu::TextureView,
    halo_blur: gpu::TextureView,
    ultra: bool,
    ultra_film: Option<(gpu::TextureView, gpu::BindGroup)>,
    /// What the film sees besides the picture: bindings 6 to 12 of `post`.
    spill: [gpu::TextureView; 7],
    cinema: Option<anamorphic::Glass>,
    capture: Option<Capture>,
}
fn reflection_size(w: u32, h: u32, reflections: u8) -> (u32, u32) {
    let div = match reflections {
        0 => 4,
        1 | 2 => 3,
        _ => 2,
    };
    ((w / div).max(1), (h / div).max(1))
}
struct ReflectionTargets {
    rw: u32,
    rh: u32,
    reflection: [gpu::TextureView; 3],
    floor_mip0: gpu::TextureView,
    floor_mips: Vec<(gpu::TextureView, gpu::BindGroup)>,
    reflection_depth: gpu::TextureView,
    glass: gpu::BindGroup,
}
fn reflection_targets(
    d: &gpu::Device,
    p: &Pipelines,
    w: u32,
    h: u32,
    reflections: u8,
    sampler: &gpu::Sampler,
    fallback: &gpu::TextureView,
) -> ReflectionTargets {
    let (rw, rh) = reflection_size(w, h, reflections);
    let mut floor_mip0 = fallback.clone();
    let mut floor_mips = Vec::new();
    let reflection = std::array::from_fn(|i| {
        if i == 0 && reflections > 0 {
            let mip_count = if reflections >= 3 && rw >= 32 && rh >= 32 {
                5
            } else if rw >= 16 && rh >= 16 {
                4
            } else {
                1
            };
            let tex = d.create_texture(&gpu::TextureDescriptor {
                label: Some("Floor reflection"),
                size: gpu::Extent3d {
                    width: rw,
                    height: rh,
                    depth_or_array_layers: 1,
                },
                dimension: gpu::TextureDimension::D2,
                mip_level_count: mip_count,
                sample_count: 1,
                format: pipeline::HDR,
                usage: Tex::TEXTURE_BINDING | Tex::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let mip_view = |level| {
                tex.create_view(&gpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            };
            floor_mip0 = mip_view(0);
            let mut prev = floor_mip0.clone();
            for level in 1..mip_count {
                let next = mip_view(level);
                let bg = group(d, &p.mip, &[TV(&prev), S(sampler)]);
                floor_mips.push((next.clone(), bg));
                prev = next;
            }
            tex.create_view(&Default::default())
        } else {
            // Slots 1 (mirror) and 2 (estuary) allocate lazily when first needed.
            fallback.clone()
        }
    });
    let (depth_w, depth_h) = if reflections > 0 { (rw, rh) } else { (1, 1) };
    let reflection_depth = target(d, depth_w, depth_h, pipeline::DEPTH, Tex::TEXTURE_BINDING)
        .create_view(&Default::default());
    let glass = pipeline::group_from(
        d,
        &p.glass,
        &[
            TV(&reflection[0]),
            TV(&reflection[1]),
            S(sampler),
            TV(&reflection[2]),
        ],
        3,
    );
    ReflectionTargets {
        rw,
        rh,
        reflection,
        floor_mip0,
        floor_mips,
        reflection_depth,
        glass,
    }
}
fn air_group(
    d: &gpu::Device,
    p: &Pipelines,
    frame: &gpu::Buffer,
    field: &gpu::TextureView,
    depth: &gpu::TextureView,
) -> gpu::BindGroup {
    pipeline::group_from(
        d,
        &p.air,
        &[frame.as_entire_binding(), TV(field), TV(depth)],
        3,
    )
}
/// What every pass between the scene and the print is bound to.
struct Negatives<'a> {
    device: &'a gpu::Device,
    layout: &'a gpu::BindGroupLayout,
    sampler: &'a gpu::Sampler,
    exposure: &'a gpu::Buffer,
    frame: &'a gpu::Buffer,
    field: &'a gpu::TextureView,
    depth: &'a gpu::TextureView,
}
impl Negatives<'_> {
    /// `source` is what the pass reads as `hdr`. The others are bindings 6 to 12.
    fn group(&self, source: &gpu::TextureView, others: [&gpu::TextureView; 7]) -> gpu::BindGroup {
        let [a, b, c, stars, glow, read, air_z] = others;
        group(
            self.device,
            self.layout,
            &[
                TV(source),
                S(self.sampler),
                self.exposure.as_entire_binding(),
                self.frame.as_entire_binding(),
                TV(self.field),
                TV(self.depth),
                TV(a),
                TV(b),
                TV(c),
                TV(stars),
                TV(glow),
                TV(read),
                TV(air_z),
            ],
        )
    }
}
impl Targets {
    fn new(
        d: &gpu::Device,
        p: &Pipelines,
        (w, h): (u32, u32),
        (exposure, frames): (&gpu::Buffer, &[gpu::Buffer; VIEWS]),
        field: &gpu::Texture,
        reflections: u8,
        ultra: bool,
    ) -> Self {
        let full = |format, usage| target(d, w, h, format, usage | Tex::TEXTURE_BINDING);
        let hdr = full(pipeline::HDR, Tex::STORAGE_BINDING).create_view(&Default::default());
        let fresh = full(pipeline::HDR, Tex::empty()).create_view(&Default::default());
        let settled = [
            full(pipeline::HDR, Tex::STORAGE_BINDING).create_view(&Default::default()),
            full(pipeline::HDR, Tex::STORAGE_BINDING).create_view(&Default::default()),
        ];
        let stride = full(pipeline::STRIDE, Tex::empty()).create_view(&Default::default());
        let depth =
            target(d, w, h, pipeline::DEPTH, Tex::TEXTURE_BINDING).create_view(&Default::default());
        let sampler = d.create_sampler(&gpu::SamplerDescriptor {
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            mipmap_filter: gpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let settle = std::array::from_fn(|i| {
            group(
                d,
                &p.temporal,
                &[
                    frames[STAGE].as_entire_binding(),
                    TV(&fresh),
                    TV(&settled[1 - i]),
                    TV(&depth),
                    TV(&stride),
                    S(&sampler),
                    TV(&hdr),
                    TV(&settled[i]),
                ],
            )
        });
        let fallback =
            target(d, 1, 1, pipeline::HDR, Tex::TEXTURE_BINDING).create_view(&Default::default());
        let blank = pipeline::group_from(
            d,
            &p.glass,
            &[TV(&fallback), TV(&fallback), S(&sampler), TV(&fallback)],
            3,
        );
        let ReflectionTargets {
            rw,
            rh,
            reflection,
            floor_mip0,
            floor_mips,
            reflection_depth,
            glass,
        } = reflection_targets(d, p, w, h, reflections, &sampler, &fallback);
        let waterline_depth = target(d, 1, 1, pipeline::DEPTH, Tex::TEXTURE_BINDING)
            .create_view(&Default::default());
        let hdr_rgb = pipeline::hdr_rgb(d);
        let diffusion = [
            (4, pipeline::HDR),
            (16, hdr_rgb),
            (2, pipeline::HDR),
            (2, hdr_rgb),
        ]
        .map(|(scale, fmt)| {
            target(
                d,
                (w / scale).max(1),
                (h / scale).max(1),
                fmt,
                Tex::TEXTURE_BINDING,
            )
            .create_view(&Default::default())
        });
        let air_depth = target(
            d,
            (w / 2).max(1),
            (h / 2).max(1),
            gpu::TextureFormat::R16Float,
            Tex::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let glow_blur = target(
            d,
            (w / 4).max(1),
            (h / 4).max(1),
            hdr_rgb,
            Tex::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let halo_blur = target(
            d,
            (w / 16).max(1),
            (h / 16).max(1),
            hdr_rgb,
            Tex::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let field = field.create_view(&Default::default());
        let film = Negatives {
            device: d,
            layout: &p.film,
            sampler: &sampler,
            exposure,
            frame: &frames[STAGE],
            field: &field,
            depth: &depth,
        };
        let reading = target(
            d,
            1,
            1,
            pipeline::HDR,
            Tex::TEXTURE_BINDING | Tex::STORAGE_BINDING,
        )
        .create_view(&Default::default());
        let meter_state = storage(d, "Meter state", Use::STORAGE, 16);
        let meter_out = pipeline::group_from(
            d,
            &p.meter_out,
            &[meter_state.as_entire_binding(), TV(&reading)],
            2,
        );
        let mw = w.clamp(1, 576);
        let mh = ((h * mw) / w.max(1)).clamp(1, 512);
        let memory =
            target(d, mw, mh, pipeline::HDR, Tex::TEXTURE_BINDING).create_view(&Default::default());
        let afterimage = group(
            d,
            &p.remember,
            &[
                TV(&memory),
                S(&sampler),
                exposure.as_entire_binding(),
                frames[STAGE].as_entire_binding(),
            ],
        );
        // Only the later passes look at more than one picture.
        let alone =
            |source| film.group(source, [&hdr, &hdr, &hdr, &hdr, &hdr, &fallback, &fallback]);
        let optical = [alone(&hdr), alone(&diffusion[0])];
        let optical_halo = alone(&diffusion[1]);
        let air = std::array::from_fn(|pass| {
            air_group(
                d,
                p,
                &frames[pass],
                &field,
                if pass < STAGE {
                    &reflection_depth
                } else {
                    &depth
                },
            )
        });
        // Reuse `fresh` as the Ultra tonemap -> RCAS intermediate; `fresh` is
        // only read by `settle` and unused for the remainder of the frame.
        let ultra_film = ultra.then(|| {
            let bg = alone(&fresh);
            (fresh.clone(), bg)
        });
        let spill = [
            &diffusion[0],
            &halo_blur,
            &diffusion[2],
            &diffusion[3],
            &glow_blur,
            &reading,
            &air_depth,
        ]
        .map(Clone::clone);
        let post = film.group(&hdr, spill.each_ref());
        Self {
            w,
            h,
            rw,
            rh,
            temporal: Default::default(),
            fresh,
            stride,
            settle,
            settle_turn: 0,
            meter_out,
            read_at: 0.,
            clamp_linear: sampler,
            fallback,
            hdr,
            reflection,
            floor_mip0,
            floor_mips,
            reflection_depth,
            waterline_depth,
            portals: Default::default(),
            glass,
            blank,
            depth,
            post,
            optical,
            optical_halo,
            air,
            memory,
            afterimage,
            samples: mw * mh,
            history: Default::default(),
            diffusion,
            air_depth,
            glow_blur,
            halo_blur,
            ultra,
            ultra_film,
            spill,
            cinema: None,
            capture: None,
        }
    }
    fn capture(&mut self, d: &gpu::Device, format: gpu::TextureFormat) -> &Capture {
        self.capture.get_or_insert_with(|| {
            let output = target(d, self.w, self.h, format, Tex::COPY_SRC);
            let stride = (self.w * 4).next_multiple_of(gpu::COPY_BYTES_PER_ROW_ALIGNMENT);
            let staging = d.create_buffer(&gpu::BufferDescriptor {
                label: Some("Capture"),
                size: (stride * self.h) as u64,
                usage: Use::MAP_READ | Use::COPY_DST,
                mapped_at_creation: false,
            });
            Capture {
                output,
                staging,
                stride,
            }
        })
    }
    fn set_reflections(
        &mut self,
        d: &gpu::Device,
        p: &Pipelines,
        frames: &[gpu::Buffer; VIEWS],
        field: &gpu::TextureView,
        reflections: u8,
    ) {
        let ReflectionTargets {
            rw,
            rh,
            reflection,
            floor_mip0,
            floor_mips,
            reflection_depth,
            glass,
        } = reflection_targets(
            d,
            p,
            self.w,
            self.h,
            reflections,
            &self.clamp_linear,
            &self.fallback,
        );
        self.rw = rw;
        self.rh = rh;
        self.reflection = reflection;
        self.floor_mip0 = floor_mip0;
        self.floor_mips = floor_mips;
        self.reflection_depth = reflection_depth;
        self.waterline_depth = target(d, 1, 1, pipeline::DEPTH, Tex::TEXTURE_BINDING)
            .create_view(&Default::default());
        self.glass = glass;
        for pass in 0..STAGE {
            self.air[pass] = air_group(d, p, &frames[pass], field, &self.reflection_depth);
        }
    }
    fn ensure_waterline(&mut self, d: &gpu::Device, p: &Pipelines, w: u32, h: u32) {
        let (ww, wh) = (w.max(1), h.max(1));
        if self.waterline_depth.texture().width() != ww
            || self.waterline_depth.texture().height() != wh
        {
            self.waterline_depth = target(d, ww, wh, pipeline::DEPTH, Tex::TEXTURE_BINDING)
                .create_view(&Default::default());
        }
        if self.reflection[2] == self.fallback
            || self.reflection[2].texture().width() != ww
            || self.reflection[2].texture().height() != wh
        {
            self.reflection[2] = target(d, ww, wh, pipeline::HDR, Tex::TEXTURE_BINDING)
                .create_view(&Default::default());
            self.glass = pipeline::group_from(
                d,
                &p.glass,
                &[
                    TV(&self.reflection[0]),
                    TV(&self.reflection[1]),
                    S(&self.clamp_linear),
                    TV(&self.reflection[2]),
                ],
                3,
            );
        }
    }
    fn ensure_reflection(
        &mut self,
        d: &gpu::Device,
        p: &Pipelines,
        frames: &[gpu::Buffer; VIEWS],
        field: &gpu::TextureView,
        slot: usize,
    ) {
        if self.reflection_depth.texture().width() != self.rw
            || self.reflection_depth.texture().height() != self.rh
        {
            self.reflection_depth =
                target(d, self.rw, self.rh, pipeline::DEPTH, Tex::TEXTURE_BINDING)
                    .create_view(&Default::default());
            for pass in 0..STAGE {
                self.air[pass] = air_group(d, p, &frames[pass], field, &self.reflection_depth);
            }
        }
        if self.reflection[slot] == self.fallback {
            self.reflection[slot] =
                target(d, self.rw, self.rh, pipeline::HDR, Tex::TEXTURE_BINDING)
                    .create_view(&Default::default());
            self.glass = pipeline::group_from(
                d,
                &p.glass,
                &[
                    TV(&self.reflection[0]),
                    TV(&self.reflection[1]),
                    S(&self.clamp_linear),
                    TV(&self.reflection[2]),
                ],
                3,
            );
        }
    }
}

struct LightingResources {
    river_columns: gpu::Buffer,
    frost: gpu::Buffer,
    traces: gpu::Buffer,
    sampler: gpu::Sampler,
    sampler_ultra: gpu::Sampler,
    shadow_filter: gpu::Sampler,
    surfaces: gpu::TextureView,
    reliefs: gpu::TextureView,
    deck: gpu::TextureView,
    deck_n: gpu::TextureView,
    signs: gpu::TextureView,
    basin: gpu::TextureView,
    album: gpu::TextureView,
    fields: [gpu::TextureView; 2],
    sky: gpu::TextureView,
    untraced: [gpu::TextureView; 2],
}
impl LightingResources {
    fn groups(
        &self,
        d: &gpu::Device,
        layout: &gpu::BindGroupLayout,
        frame: &[gpu::Buffer; VIEWS],
        skin: &gpu::Buffer,
        (shadow, ripples, traced): (
            &gpu::TextureView,
            &gpu::TextureView,
            Option<&[gpu::TextureView; 2]>,
        ),
        ultra: bool,
    ) -> [gpu::BindGroup; VIEWS] {
        let sampler = if ultra {
            &self.sampler_ultra
        } else {
            &self.sampler
        };
        std::array::from_fn(|view| {
            let frame = &frame[view];
            // Rays start from what the stage camera sees, so only it can use them.
            let [light, mirror] = traced.filter(|_| view == STAGE).unwrap_or(&self.untraced);
            pipeline::group_indexed(
                d,
                layout,
                &[
                    (0, frame.as_entire_binding()),
                    (1, skin.as_entire_binding()),
                    (2, S(sampler)),
                    (3, TV(&self.surfaces)),
                    (4, TV(&self.reliefs)),
                    (7, TV(&self.deck)),
                    (8, TV(&self.deck_n)),
                    (9, TV(&self.signs)),
                    (10, TV(shadow)),
                    (11, S(&self.shadow_filter)),
                    (12, TV(ripples)),
                    (13, TV(&self.album)),
                    (14, TV(&self.fields[0])),
                    (15, TV(&self.fields[1])),
                    (16, TV(&self.sky)),
                    (17, self.river_columns.as_entire_binding()),
                    (18, self.frost.as_entire_binding()),
                    (19, TV(light)),
                    (20, TV(mirror)),
                    (21, self.traces.as_entire_binding()),
                ],
            )
        })
    }
}

#[cfg(target_os = "macos")]
pub(super) enum SurfaceFrame {
    Presented,
    Retry,
    Occluded,
}

const MAX_CACHED_ROOMS: usize = 3;
const MAX_CACHED_MOVER_SCENES: usize = 3;
const MAX_RECIPE_MESHES: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
struct RoomKey {
    scene: u32,
    revision: u64,
}

struct CachedRoom {
    key: RoomKey,
    instance_revision: u64,
    room: Instances,
    crafts: BTreeMap<Shape, Geometry>,
}

#[derive(Default)]
struct RoomCache {
    active: Option<RoomKey>,
    instance_revision: u64,
    suspended: VecDeque<CachedRoom>,
}

impl RoomCache {
    // Take the destination out first. On the way up from a third dream the
    // cache is full and the oldest room is the hotel, still needed two swaps later.
    fn swap(
        &mut self,
        key: RoomKey,
        instance_revision: u64,
        room: &mut Instances,
        meshes: &mut BTreeMap<Shape, Geometry>,
    ) -> bool {
        let old_instances = std::mem::replace(&mut self.instance_revision, instance_revision);
        let Some(old) = self.active.replace(key) else {
            return false;
        };
        // An edit or undo replaces the current layout. Reuse its instance
        // allocation and retire the local craft slots. Only crossing into a
        // different scene needs a place in the suspended stack.
        if old.scene == key.scene {
            meshes.retain(|shape, _| !matches!(shape, Shape::Craft(..)));
            return false;
        }
        let incoming = self
            .suspended
            .iter()
            .rposition(|c| c.key.scene == key.scene)
            .and_then(|i| self.suspended.remove(i))
            .filter(|c| c.key == key && c.instance_revision == instance_revision);
        let crafts = meshes
            .extract_if(.., |shape, _| matches!(shape, Shape::Craft(..)))
            .collect();
        if self.suspended.len() >= MAX_CACHED_ROOMS {
            self.suspended.pop_front();
        }
        self.suspended.push_back(CachedRoom {
            key: old,
            instance_revision: old_instances,
            room: std::mem::replace(room, Instances::scene()),
            crafts,
        });
        if let Some(hit) = incoming {
            *room = hit.room;
            meshes.extend(hit.crafts);
            true
        } else {
            false
        }
    }

    fn prepare(
        &mut self,
        d: &gpu::Device,
        q: &gpu::Queue,
        key: RoomKey,
        v: &View<'_>,
        room: &mut Instances,
        meshes: &mut BTreeMap<Shape, Geometry>,
    ) {
        if self.active == Some(key) {
            if self.instance_revision == v.venue.revision {
                return;
            }
            // A moving fixture only changes bounds and instance transforms.
            self.instance_revision = v.venue.revision;
        } else {
            if self.swap(key, v.venue.revision, room, meshes) {
                return;
            }
            let recipe_count = meshes
                .keys()
                .filter(|k| matches!(k, Shape::Recipe(..) | Shape::Setting(..)))
                .count();
            if recipe_count > MAX_RECIPE_MESHES {
                meshes.retain(|k, _| {
                    !matches!(k, Shape::Recipe(..) | Shape::Setting(..))
                        || v.venue.room.opaque.contains_key(k)
                        || v.venue.room.alpha.contains_key(k)
                        || self
                            .suspended
                            .iter()
                            .any(|r| r.room.draws.iter().any(|(dk, _)| dk == k))
                });
            }
        }
        room.upload(d, q, meshes, &v.venue.room);
    }
}

pub struct Renderer {
    gpu_profile: Option<gpu_profile::Profiler>,
    device: gpu::Device,
    queue: gpu::Queue,
    adapter: gpu::Adapter,
    format: gpu::TextureFormat,
    submitted: u64,
    completed: Arc<AtomicU64>,
    reflections: u8,
    shadows: u8,
    aperture_subframe: bool,
    /// Leave out the finish: night grade, bloom, colour fringes and grain.
    pub raw: bool,
    /// Anamorphic glass, unless the dream itself asks for another lens.
    pub anamorphic: bool,
    // The display drops ticks it cannot afford. Captures replay them all.
    live: bool,
    water: Option<fluid::Fluid>,
    water_supported: bool,
    probe: Option<probe::Probe>,
    costumes: std::path::PathBuf,
    basin: gpu::Texture,
    fields: volume::Fields,
    pipelines: Pipelines,
    lighting: LightingResources,
    light_depth: gpu::TextureView,
    beam_shade: gpu::BindGroup,
    light_cameras: practicals::Cameras,
    valley_depth: gpu::TextureView,
    valley: [gpu::BindGroup; VIEWS],
    depth_bindings: gpu::BindGroup,
    common: [gpu::BindGroup; VIEWS],
    frame: [gpu::Buffer; VIEWS],
    frost_state: Option<[crate::precipitation::reach::Front; 2]>,
    printed: bool,
    skin: gpu::Buffer,
    last_palette: Vec<[Mat4; PALETTE]>,
    momentum: crate::wardrobe::momentum::Momentum,
    tulle: Tulle,
    /// The triangles of the veil, and the range of each of its tiers.
    weft: (gpu::Buffer, [Range<u32>; 2]),
    exposure: gpu::Buffer,
    targets: Targets,
    meshes: BTreeMap<Shape, Geometry>,
    room: Instances,
    horizon: horizon::Horizon,
    spectrum: spectrum::Spectrum,
    foreground: Instances,
    room_cache: RoomCache,
    lamps_revision: u64,
    scene_id: Option<u32>,
    suspended_movers: VecDeque<(u32, BTreeMap<Shape, Geometry>)>,
    wardrobe: Wardrobe,
    cast: Vec<Model>,
    portraits: portraits::Studio,
    rays: Option<rays::Rays>,
    tears: [Tear; CAST],
    echoes: crate::effects::Echoes,
    lights: [Option<(gpu::Buffer, venue::LightField)>; 3],
    sparks: gpu::Buffer,
    pub description: String,
}
impl Renderer {
    /// Frames of one instant that a fixed camera needs for a clean picture.
    pub const SETTLE: u32 = 2 * temporal::CYCLE;
    pub fn new(
        res: &Resources,
        instance: &gpu::Instance,
        surface: Option<&gpu::Surface>,
        w: u32,
        h: u32,
    ) -> Result<Self> {
        Self::with_quality(res, instance, surface, w, h, (2, 2))
    }
    pub fn with_quality(
        res: &Resources,
        instance: &gpu::Instance,
        surface: Option<&gpu::Surface>,
        w: u32,
        h: u32,
        quality: (u8, u8),
    ) -> Result<Self> {
        let (w, h) = (w.max(1), h.max(1));
        let start = Instant::now();
        let adapter = pollster::block_on(instance.request_adapter(&gpu::RequestAdapterOptions {
            power_preference: gpu::PowerPreference::HighPerformance,
            compatible_surface: surface,
            force_fallback_adapter: false,
            ..Default::default()
        }))?;
        let info = adapter.get_info();
        let description = format!("{} / {:?}", info.name, info.backend);
        let format = if let Some(s) = surface {
            let caps = s.get_capabilities(&adapter);
            caps.formats
                .iter()
                .copied()
                .find(|f| *f == pipeline::OUTPUT)
                .or_else(|| caps.formats.first().copied())
                .context("No display format")?
        } else {
            pipeline::OUTPUT
        };
        let ray_features = rays::features(&adapter);
        let (d, q) = pollster::block_on(adapter.request_device(&gpu::DeviceDescriptor {
            label: Some(crate::GAME_TITLE),
            required_features: gpu_profile::features(&adapter)
                | ray_features
                | (adapter.features()
                    & (gpu::Features::TEXTURE_COMPRESSION_BC
                        | gpu::Features::RG11B10UFLOAT_RENDERABLE
                        | gpu::Features::PIPELINE_CACHE)),
            required_limits: rays::limits(&adapter),
            experimental_features: if ray_features.is_empty() {
                gpu::ExperimentalFeatures::disabled()
            } else {
                // SAFETY: ray queries are the only experimental feature asked for.
                unsafe { gpu::ExperimentalFeatures::enabled() }
            },
            ..Default::default()
        }))?;
        let reflections = quality.0.min(3);
        let shadows = quality.1.min(3);
        let ultra = reflections >= 3 || shadows >= 3;
        let rt_enabled = !rays::input(&d).is_empty();
        // Submit the sky panorama early so its compute work finishes on the GPU
        // while the CPU compiles startup pipelines, decodes textures and rigs the cast.
        let (sky, wardrobe) = rayon::join(
            || skylight::panorama(&d, &q),
            || Wardrobe::load(&res.wardrobe),
        );
        let wardrobe = wardrobe?;
        struct PreparedPart {
            full: Range<u32>,
            mid: Range<u32>,
            lod: Range<u32>,
            far: Range<u32>,
            albedo: String,
            normal: String,
            material: gpu::Buffer,
            joints: venue::Joints,
            finish: Finish,
            kind: reflections::SkinKind,
            minor: bool,
        }
        struct PreparedActor {
            head: Head,
            limbs: Vec<rays::Limb>,
            seams: crate::fire::Seams,
            joints: venue::Joints,
            grain_joints: venue::Joints,
            samples: gpu::Buffer,
            surface: Vec<crate::wardrobe::SkinVertex>,
            vertices: gpu::Buffer,
            indices: gpu::Buffer,
            mid_indices: gpu::Buffer,
            mid_count: u32,
            lod_indices: gpu::Buffer,
            lod_count: u32,
            far_indices: gpu::Buffer,
            far_count: u32,
            strike_mesh: StrikeMesh,
            parts: Vec<PreparedPart>,
            tulle: Option<Tulle>,
            outfit: Option<(crate::wardrobe::outfit::Outfit, gpu::Buffer)>,
        }
        let weft = tulle::weft();
        let weft = (init(&d, "Veil", Use::INDEX, cast_slice(&weft.0)), weft.1);
        let ((pipelines, maps), ((prepared_cast, (signs, album)), (spectrum, rays))) = rayon::join(
            || {
                rayon::join(
                    || {
                        Pipelines::new(
                            &d,
                            pipeline::StartupConfig {
                                adapter: &adapter,
                                output: format,
                                reflections,
                                ultra,
                                rt_enabled,
                            },
                        )
                    },
                    || texture::maps(&d, &q, res, &wardrobe),
                )
            },
            || {
                rayon::join(
                    || {
                        rayon::join(
                            || {
                                use rayon::prelude::*;
                                wardrobe
                                    .actors()
                                    .par_iter()
                                    .enumerate()
                                    .map(|(id, a)| -> Result<PreparedActor> {
                                        let (mut v, mut i) = a.mesh(&res.wardrobe)?;
                                        let mut sections = a.parts.clone();
                                        crate::wardrobe::satin::fit(&mut v, &mut i, &mut sections)?;
                                        crate::wardrobe::cloth::round(
                                            &mut v,
                                            &mut i,
                                            &mut sections,
                                        );
                                        crate::wardrobe::cloth::drape(
                                            &mut v, &i, &sections, &a.joints, id,
                                        );
                                        crate::wardrobe::trim::curve(&mut v, &mut i, &mut sections);
                                        crate::wardrobe::trim::tuck(&mut v, &i, &sections);
                                        crate::wardrobe::cloth::hem(&mut v, &mut i, &mut sections);
                                        crate::wardrobe::trim::cuffs(&mut v, &mut i, &mut sections, &a.joints);
                                        faces::shade(&mut v, &i, &sections, a.height);
                                        faces::layers(&mut v, &i, &sections, a.height);
                                        crate::wardrobe::cloth::crease(
                                            &mut v, &i, &sections, &a.joints,
                                        );
                                        let mouth = crate::wardrobe::teeth::fit(&mut v, &mut i, &mut sections);
                                        let face = crate::wardrobe::hair::grow(
                                            &mut v,
                                            &mut i,
                                            &mut sections,
                                            id,
                                            a.height,
                                        )?;
                                        a.fit_forearms(&mut v);
                                        let head = Head::new(&v[..face], &i, &sections, wardrobe.eyes(id), mouth);
                                        let tulle = (id == 0).then(|| Tulle::new(&v));
                                        let cloud = diffraction::cloud(&v, &i, &sections);
                                        let seams = crate::fire::Seams::fit(&cloud, a.joints[3])
                                            .with_context(|| {
                                                format!("No clothing surface on {}", a.file)
                                            })?;
                                        let marks = seams.marks();
                                        let outfit = (id >= 8).then(|| {
                                            let mut cloth =
                                                vec![[1., 1., 1., a.height], [0.8, 0., 0., 28.]];
                                            cloth.extend(marks);
                                            let mut cut = crate::wardrobe::outfit::cut(
                                                &v, &i, &sections, &a.joints, id, a.height,
                                            );
                                            (cut.far, cut.far_pieces) =
                                                reflections::simplify_outfit(&cut);
                                            let cloth = cast_slice(&cloth);
                                            (cut, init(&d, "Streetwear", Use::UNIFORM, cloth))
                                        });
                                        let mut first = 0u32;
                                        let mut lod_spec = Vec::with_capacity(sections.len());
                                        for p in &sections {
                                            let end = first + p.indices as u32;
                                            let kind = match p.kind.as_str() {
                                                "hair" => reflections::SkinKind::Hair,
                                                "skin" => reflections::SkinKind::Skin,
                                                "eye" => reflections::SkinKind::Eye,
                                                "brow" => reflections::SkinKind::Brow,
                                                "lash" => reflections::SkinKind::Lash,
                                                _ => reflections::SkinKind::Cloth,
                                            };
                                            lod_spec.push((first..end, kind));
                                            first = end;
                                        }
                                        let (mut mid_idx, mid_ranges) = reflections::simplify_skin(
                                            &v,
                                            &i,
                                            &lod_spec,
                                            reflections::SkinLodSpec {
                                                skin_step: 0.0075,
                                                cloth_step: 0.013,
                                                uv_bins: 14.,
                                                hair_keep: 0.35,
                                                keep_eyes: true,
                                                keep_brows: true,
                                            },
                                        );
                                        let (mut lod_idx, lod_ranges) = reflections::simplify_skin(
                                            &v,
                                            &i,
                                            &lod_spec,
                                            reflections::SkinLodSpec {
                                                skin_step: 0.020,
                                                cloth_step: 0.025,
                                                uv_bins: 8.,
                                                hair_keep: 0.25,
                                                keep_eyes: false,
                                                keep_brows: false,
                                            },
                                        );
                                        let (mut far_idx, far_ranges) = reflections::simplify_skin(
                                            &v,
                                            &i,
                                            &lod_spec,
                                            reflections::SkinLodSpec {
                                                skin_step: 0.042,
                                                cloth_step: 0.048,
                                                uv_bins: 6.,
                                                hair_keep: 0.15,
                                                keep_eyes: false,
                                                keep_brows: false,
                                            },
                                        );
                                        let mid_count = mid_idx.len() as u32;
                                        let lod_count = lod_idx.len() as u32;
                                        let far_count = far_idx.len() as u32;
                                        let mut parts = Vec::with_capacity(sections.len());
                                        let mut hues = Vec::with_capacity(sections.len());
                                        for ((((p, (range, kind)), mid_range), lod_range), far_range) in sections
                                            .iter()
                                            .zip(lod_spec)
                                            .zip(mid_ranges)
                                            .zip(lod_ranges)
                                            .zip(far_ranges)
                                        {
                                            let minor = matches!(
                                                kind,
                                                reflections::SkinKind::Eye
                                                    | reflections::SkinKind::Brow
                                                    | reflections::SkinKind::Lash
                                            );
                                            let geometry::Paint(mut tint, params) =
                                                texture::fabric(p, id);
                                            hues.push((
                                                range.clone(),
                                                Vec4::from(tint).truncate() * rays::worn(&p.kind),
                                            ));
                                            tint[3] = a.height;
                                            let mut fabric = vec![tint, params];
                                            fabric.extend(marks);
                                            let finish = match p.kind.as_str() {
                                                "hair" => Finish::Frayed,
                                                "brow" | "lash" => Finish::Soft,
                                                _ => Finish::Solid,
                                            };
                                            if finish == Finish::Solid {
                                                for (ids, r) in [
                                                    (&mut i, &range),
                                                    (&mut mid_idx, &mid_range),
                                                    (&mut lod_idx, &lod_range),
                                                    (&mut far_idx, &far_range),
                                                ] {
                                                    reuse::order(
                                                        &mut ids[r.start as usize..r.end as usize],
                                                    );
                                                }
                                            }
                                            if p.kind == "skin" || p.kind == "hair" || finish == Finish::Soft {
                                                // A face never burns. Its scalp and brows take the colour
                                                // of its hair.
                                                fabric[2] = texture::hair_tint(id);
                                                fabric[3..5].fill([0.; 4]);
                                            }
                                            let material = init(
                                                &d,
                                                "Fabric",
                                                Use::UNIFORM,
                                                cast_slice(&fabric),
                                            );
                                            // The bride's gown and shoes are plain,
                                            // whatever was scanned.
                                            let plain = p.kind == "bridal"
                                                || (id == 0 && p.kind == "shoe");
                                            let albedo = if plain {
                                                String::new()
                                            } else {
                                                p.albedo.clone()
                                            };
                                            let normal = p
                                                .normal
                                                .clone()
                                                .unwrap_or_else(|| "flat".to_owned());
                                            let joints = venue::Joints::for_part(
                                                &v,
                                                &i[range.start as usize..range.end as usize],
                                            );
                                            parts.push(PreparedPart {
                                                full: range,
                                                mid: mid_range,
                                                lod: lod_range,
                                                far: far_range,
                                                albedo,
                                                normal,
                                                material,
                                                joints,
                                                finish,
                                                kind,
                                                minor,
                                            });
                                        }
                                        Ok(PreparedActor {
                                            head,
                                            limbs: rays::limbs(&v, &i, &hues),
                                            seams,
                                            joints: venue::Joints::new(&v),
                                            grain_joints: venue::Joints::new(&cloud),
                                            samples: init(
                                                &d,
                                                "Silver grains",
                                                Use::VERTEX,
                                                cast_slice(&diffraction::corners(&cloud)),
                                            ),
                                            surface: cloud[..256].to_vec(),
                                            vertices: init(&d, &a.file, Use::VERTEX, cast_slice(&v)),
                                            indices: init(
                                                &d,
                                                "Skin elements",
                                                Use::INDEX,
                                                cast_slice(&i),
                                            ),
                                            mid_indices: init(
                                                &d,
                                                "Skin mid LOD elements",
                                                Use::INDEX,
                                                cast_slice(&mid_idx),
                                            ),
                                            mid_count,
                                            lod_indices: init(
                                                &d,
                                                "Skin LOD elements",
                                                Use::INDEX,
                                                cast_slice(&lod_idx),
                                            ),
                                            lod_count,
                                            far_indices: init(
                                                &d,
                                                "Skin far LOD elements",
                                                Use::INDEX,
                                                cast_slice(&far_idx),
                                            ),
                                            far_count,
                                            strike_mesh: StrikeMesh::new(&v, i, &sections),
                                            parts,
                                            tulle,
                                            outfit,
                                        })
                                    })
                                    .collect::<Result<Vec<_>>>()
                            },
                            || rayon::join(|| texture::signs(&d, &q), || texture::album(&d, &q)),
                        )
                    },
                    || {
                        rayon::join(
                            || spectrum::Spectrum::new(&d),
                            || (reflections >= 2).then(|| rays::Rays::new(&d, &q)).flatten(),
                        )
                    },
                )
            },
        );
        let maps = maps?;
        let signs = signs?;
        let album = album?;
        let prepared_cast = prepared_cast?;
        // Reclaim completed panorama and texture upload staging buffers before
        // allocating large shadow maps and render targets.
        let _ = d.poll(gpu::PollType::Poll);
        let frame =
            std::array::from_fn(|_| storage(&d, "Camera", Use::UNIFORM, size_of::<Frame>() as u64));
        let frost = storage(
            &d,
            "Frost fronts",
            Use::UNIFORM,
            size_of::<[crate::precipitation::reach::Front; 2]>() as u64,
        );
        let traces = storage(
            &d,
            "Shoe prints",
            Use::UNIFORM,
            size_of::<crate::game::traces::Sheet>() as u64,
        );
        let skin = storage(
            &d,
            "Pose palette",
            Use::STORAGE,
            VEIL + 16 * tulle::POINTS as u64,
        );
        let exposure = storage(&d, "Exposure", Use::UNIFORM, 64);
        let sampler = d.create_sampler(&gpu::SamplerDescriptor {
            address_mode_u: gpu::AddressMode::Repeat,
            address_mode_v: gpu::AddressMode::Repeat,
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            mipmap_filter: gpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        let sampler_ultra = d.create_sampler(&gpu::SamplerDescriptor {
            address_mode_u: gpu::AddressMode::Repeat,
            address_mode_v: gpu::AddressMode::Repeat,
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            mipmap_filter: gpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 16,
            ..Default::default()
        });
        let n = crate::basin::N as u32;
        let basin = target(
            &d,
            n,
            n * 3,
            gpu::TextureFormat::Rgba8Unorm,
            Tex::TEXTURE_BINDING | Tex::COPY_DST,
        );
        let basin_view = basin.create_view(&gpu::TextureViewDescriptor {
            dimension: Some(gpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let atlas = practicals::Atlas::new(shadows);
        let light_cameras = practicals::Cameras::new(&d, &pipelines.projection);
        let light_depth = target(
            &d,
            atlas.width(),
            atlas.height(),
            pipeline::DEPTH,
            Tex::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let shadow_filter = d.create_sampler(&gpu::SamplerDescriptor {
            compare: Some(gpu::CompareFunction::LessEqual),
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            ..Default::default()
        });
        let depth_bindings = group(
            &d,
            &pipelines.occlusion,
            &[frame[3].as_entire_binding(), skin.as_entire_binding()],
        );
        let fields = volume::Fields::new(&d);
        let field_views = fields
            .textures()
            .each_ref()
            .map(|f| f.create_view(&Default::default()));
        // Both sets bind the same shadow slot, with a different range and
        // field of view. Distant scenery never pollutes the indoor atlas.
        let valley_size = atlas.valley();
        let valley_depth = target(
            &d,
            valley_size,
            valley_size,
            pipeline::VALLEY_DEPTH,
            Tex::TEXTURE_BINDING | Tex::COPY_DST,
        )
        .create_view(&Default::default());
        let river_columns = horizon::water::buffer(&d);
        let lighting = LightingResources {
            river_columns,
            frost,
            traces,
            sampler,
            sampler_ultra,
            shadow_filter,
            surfaces: maps["surfaces"].clone(),
            reliefs: maps["reliefs"].clone(),
            deck: maps["deck_diff.jpg"].clone(),
            deck_n: maps["deck_nor_gl.jpg"].clone(),
            signs,
            basin: basin_view,
            album,
            fields: field_views,
            sky,
            untraced: rays::untraced(&d),
        };
        let common = lighting.groups(
            &d,
            &pipelines.common,
            &frame,
            &skin,
            (&light_depth, &lighting.basin, None),
            ultra,
        );
        let beam_shade = group(
            &d,
            &pipelines.shade,
            &[TV(&light_depth), S(&lighting.shadow_filter)],
        );
        let valley = lighting.groups(
            &d,
            &pipelines.common,
            &frame,
            &skin,
            (&valley_depth, &spectrum.view, None),
            ultra,
        );
        let mut tulle = None;
        let cast: Vec<Model> = prepared_cast
            .into_iter()
            .map(|a| {
                if let Some(t) = a.tulle {
                    tulle = Some(t);
                }
                let parts = a
                    .parts
                    .into_iter()
                    .map(|p| {
                        let binding = group(
                            &d,
                            &pipelines.cloth,
                            &[
                                TV(&maps[p.albedo.as_str()]),
                                TV(&maps[p.normal.as_str()]),
                                p.material.as_entire_binding(),
                            ],
                        );
                        CastPart {
                            full: p.full,
                            mid: p.mid,
                            lod: p.lod,
                            far: p.far,
                            material: binding,
                            joints: p.joints,
                            finish: p.finish,
                            kind: p.kind,
                            minor: p.minor,
                            solid_opaque: p.finish == Finish::Solid
                                && (p.albedo.is_empty()
                                    || p.albedo.ends_with(".jpg")
                                    || p.albedo.ends_with(".jpeg")),
                        }
                    })
                    .collect();
                let outfit = a.outfit.map(|(cut, cloth)| Outfit {
                    joints: venue::Joints::new(&cut.vertices),
                    vertices: init(&d, "Streetwear", Use::VERTEX, cast_slice(&cut.vertices)),
                    shapes: [(&cut.indices, cut.pieces), (&cut.far, cut.far_pieces)].map(
                        |(i, pieces)| {
                            (
                                init(&d, "Streetwear elements", Use::INDEX, cast_slice(i)),
                                pieces,
                            )
                        },
                    ),
                    hides: cut.hides,
                    material: group(
                        &d,
                        &pipelines.cloth,
                        &[TV(&maps[""]), TV(&maps["flat"]), cloth.as_entire_binding()],
                    ),
                });
                Model {
                    outfit,
                    head: a.head,
                    limbs: a.limbs,
                    seams: a.seams,
                    joints: a.joints,
                    grain_joints: a.grain_joints,
                    samples: a.samples,
                    surface: a.surface,
                    vertices: a.vertices,
                    indices: a.indices,
                    mid_indices: a.mid_indices,
                    mid_count: a.mid_count,
                    lod_indices: a.lod_indices,
                    lod_count: a.lod_count,
                    far_indices: a.far_indices,
                    far_count: a.far_count,
                    strike_mesh: a.strike_mesh,
                    parts,
                }
            })
            .collect();
        let water_supported = fluid::supported(&d, &adapter);
        let targets = Targets::new(
            &d,
            &pipelines,
            (w, h),
            (&exposure, &frame),
            &fields.textures()[0],
            reflections,
            ultra,
        );
        // Grow on demand up to 98,304 particles so calm scenes avoid 3 MB idle VRAM.
        let sparks = storage(
            &d,
            "Afterglow",
            Use::VERTEX,
            (4096 * size_of::<LightPoint>()) as u64,
        );
        pipelines.start_warmup();
        eprintln!(
            "{description}, {w}x{h}, {} meshes, {} texture maps, ready in {:.2}s",
            cast.len(),
            maps.len(),
            start.elapsed().as_secs_f32()
        );
        Ok(Self {
            gpu_profile: gpu_profile::Profiler::new(&d, &q),
            device: d,
            queue: q,
            adapter,
            format,
            submitted: 0,
            completed: Arc::new(AtomicU64::new(0)),
            reflections,
            shadows,
            aperture_subframe: false,
            raw: false,
            anamorphic: false,
            live: false,
            water: None,
            probe: None,
            water_supported,
            costumes: res.wardrobe.clone(),
            basin,
            fields,
            pipelines,
            lighting,
            light_depth,
            beam_shade,
            light_cameras,
            valley_depth,
            valley,
            depth_bindings,
            common,
            frame,
            frost_state: None,
            printed: false,
            skin,
            last_palette: vec![],
            momentum: Default::default(),
            tulle: tulle.context("Nobody wears the veil")?,
            weft,
            exposure,
            targets,
            meshes: BTreeMap::new(),
            room: Instances::scene(),
            horizon: horizon::Horizon::new(valley_size),
            spectrum,
            foreground: Instances::scene(),
            room_cache: RoomCache::default(),
            lamps_revision: 0,
            scene_id: None,
            suspended_movers: VecDeque::new(),
            wardrobe,
            cast,
            portraits: portraits::Studio::new(maps),
            rays,
            tears: [Tear::default(); CAST],
            echoes: Default::default(),
            lights: [const { None }; 3],
            sparks,
            description,
        })
    }
    pub fn is_ultra(&self) -> bool {
        self.reflections >= 3 || self.shadows >= 3
    }
    /// Set live quality tiers (`0` = Low, `1` = Medium, `2` = High, `3` = Ultra).
    pub fn set_quality(&mut self, reflections: u8, shadows: u8) {
        let reflections = reflections.min(3);
        let shadows = shadows.min(3);
        let was_ultra = self.is_ultra();
        let refl_changed = reflections != self.reflections;
        let shad_changed = shadows != self.shadows;
        self.reflections = reflections;
        self.shadows = shadows;
        let now_ultra = self.is_ultra();
        let dropped_rays = if self.reflections >= 2 {
            if self.rays.is_none() {
                self.rays = rays::Rays::new(&self.device, &self.queue);
            }
            false
        } else {
            self.rays.as_mut().is_some_and(|r| r.drop_canvas())
        };
        if was_ultra != now_ultra {
            if let Some(scene) = &mut self.rays {
                scene.drop_canvas();
            }
            self.targets = Targets::new(
                &self.device,
                &self.pipelines,
                (self.targets.w, self.targets.h),
                (&self.exposure, &self.frame),
                &self.fields.textures()[0],
                self.reflections,
                now_ultra,
            );
            self.rebuild_shadows();
        } else {
            if refl_changed {
                self.targets.set_reflections(
                    &self.device,
                    &self.pipelines,
                    &self.frame,
                    &self.lighting.fields[0],
                    reflections,
                );
            }
            if shad_changed {
                self.rebuild_shadows();
            } else if dropped_rays {
                self.common = self.lighting.groups(
                    &self.device,
                    &self.pipelines.common,
                    &self.frame,
                    &self.skin,
                    (&self.light_depth, &self.lighting.basin, None),
                    now_ultra,
                );
            }
            if refl_changed || shad_changed {
                self.targets.temporal.reset();
            }
        }
    }
    fn rebuild_shadows(&mut self) {
        // It holds on to the old shadow maps.
        self.probe = None;
        let ultra = self.is_ultra();
        let atlas = practicals::Atlas::new(self.shadows);
        let valley = atlas.valley();
        self.light_depth = target(
            &self.device,
            atlas.width(),
            atlas.height(),
            pipeline::DEPTH,
            Tex::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        self.beam_shade = group(
            &self.device,
            &self.pipelines.shade,
            &[TV(&self.light_depth), S(&self.lighting.shadow_filter)],
        );
        self.valley_depth = target(
            &self.device,
            valley,
            valley,
            pipeline::VALLEY_DEPTH,
            Tex::TEXTURE_BINDING | Tex::COPY_DST,
        )
        .create_view(&Default::default());
        self.common = self.lighting.groups(
            &self.device,
            &self.pipelines.common,
            &self.frame,
            &self.skin,
            (
                &self.light_depth,
                &self.lighting.basin,
                self.rays.as_ref().and_then(rays::Rays::lit),
            ),
            ultra,
        );
        self.valley = self.lighting.groups(
            &self.device,
            &self.pipelines.common,
            &self.frame,
            &self.skin,
            (&self.valley_depth, &self.spectrum.view, None),
            ultra,
        );
        self.horizon.resize_shadow(&self.device, valley);
    }
    pub fn resize(&mut self, w: u32, h: u32, surface: Option<&gpu::Surface>) -> Result<()> {
        if w == 0 || h == 0 {
            return Ok(());
        }
        let ultra = self.is_ultra();
        if self.targets.w != w || self.targets.h != h || self.targets.ultra != ultra {
            if self.rays.as_mut().is_some_and(rays::Rays::drop_canvas) {
                self.common = self.lighting.groups(
                    &self.device,
                    &self.pipelines.common,
                    &self.frame,
                    &self.skin,
                    (&self.light_depth, &self.lighting.basin, None),
                    ultra,
                );
            }
            self.targets = Targets::new(
                &self.device,
                &self.pipelines,
                (w, h),
                (&self.exposure, &self.frame),
                &self.fields.textures()[0],
                self.reflections,
                ultra,
            );
        }
        if let Some(s) = surface {
            let mut conf = s
                .get_default_config(&self.adapter, w, h)
                .context("Invalid surface configuration")?;
            conf.format = self.format;
            conf.present_mode = gpu::PresentMode::AutoVsync;
            s.configure(&self.device, &conf);
        }
        Ok(())
    }
    pub fn size(&self) -> [u32; 2] {
        [self.targets.w, self.targets.h]
    }
    /// Non-blocking count of 3D frames still executing on the GPU.
    pub fn in_flight(&self) -> u64 {
        if self.submitted > self.completed.load(Ordering::Acquire) {
            let _ = self.device.poll(gpu::PollType::Poll);
        }
        self.submitted
            .saturating_sub(self.completed.load(Ordering::Acquire))
    }
    #[cfg(target_os = "macos")]
    pub fn present(&mut self, view: View, s: &gpu::Surface) -> Result<SurfaceFrame> {
        let image = match s.get_current_texture() {
            gpu::CurrentSurfaceTexture::Success(i) | gpu::CurrentSurfaceTexture::Suboptimal(i) => i,
            gpu::CurrentSurfaceTexture::Lost | gpu::CurrentSurfaceTexture::Outdated => {
                self.resize(self.targets.w, self.targets.h, Some(s))?;
                return Ok(SurfaceFrame::Retry);
            }
            gpu::CurrentSurfaceTexture::Timeout => return Ok(SurfaceFrame::Retry),
            gpu::CurrentSurfaceTexture::Occluded => return Ok(SurfaceFrame::Occluded),
            gpu::CurrentSurfaceTexture::Validation => {
                anyhow::bail!("Failed to acquire display surface")
            }
        };
        let target = image.texture.create_view(&Default::default());
        self.live = true;
        self.render(view, &target, false)?;
        self.queue.present(image);
        // Release one-shot photograph capture buffers once back in live native play.
        self.targets.capture = None;
        Ok(SurfaceFrame::Presented)
    }

    pub fn offscreen(&mut self, view: View) -> Result<()> {
        let output = self
            .targets
            .capture(&self.device, self.format)
            .output
            .create_view(&Default::default());
        self.render(view, &output, false)?;
        self.device.poll(gpu::PollType::wait_indefinitely())?;
        Ok(())
    }
    #[cfg(test)]
    pub(crate) fn water_actor(&self) -> Option<usize> {
        self.water.as_ref().map(fluid::Fluid::actor)
    }

    pub fn readback_aperture(&mut self, view: View) -> Result<image::RgbaImage> {
        self.aperture_subframe = true;
        let result = self.readback(view, false);
        self.aperture_subframe = false;
        result
    }
    pub fn readback(&mut self, view: View, bgra: bool) -> Result<image::RgbaImage> {
        let output = self
            .targets
            .capture(&self.device, self.format)
            .output
            .create_view(&Default::default());
        self.render(view, &output, true)?;
        let t = &self.targets;
        let capture = t.capture.as_ref().expect("capture initialized");
        let slice = capture.staging.slice(..);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        slice.map_async(gpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(gpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        let data = slice.get_mapped_range()?;
        let mut bytes = Vec::with_capacity((t.w * t.h * 4) as usize);
        for row in data.chunks_exact(capture.stride as usize) {
            bytes.extend_from_slice(&row[..t.w as usize * 4]);
        }
        drop(data);
        capture.staging.unmap();
        let stored_bgra = matches!(
            self.format,
            gpu::TextureFormat::Bgra8Unorm | gpu::TextureFormat::Bgra8UnormSrgb
        );
        if bgra != stored_bgra {
            for px in bytes.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }
        }
        image::RgbaImage::from_raw(t.w, t.h, bytes).context("Invalid capture stride")
    }

    fn prism_field(d: &gpu::Device, shell: usize) -> (gpu::Buffer, venue::LightField) {
        let mut field = match shell {
            0 => crate::effects::field(),
            _ => crate::effects::spectrum(shell == 2),
        };
        let lights = venue::LightField::build(&mut field);
        (init(d, "Prism", Use::VERTEX, cast_slice(&field)), lights)
    }

    fn prepare_scene(&mut self, v: &View, light_shell: Option<usize>) {
        let d = &self.device;
        let q = &self.queue;
        let key = RoomKey {
            scene: v.scene_id,
            revision: v.revision,
        };
        let changed = self.room_cache.active != Some(key);
        if changed {
            // Samples were gathered against the old world and cast.
            self.echoes = Default::default();
        }
        let landscape = horizon::LandscapeView::new(v);
        let table = &self.lighting.river_columns;
        let horizon = &mut self.horizon;
        let pending = horizon.resolve(d, q, table, landscape);
        let relight = changed || self.lamps_revision != v.venue.lamps_revision;
        if relight && let Some(probe) = &mut self.probe {
            probe.refresh();
        }
        let mut room = || {
            self.room_cache
                .prepare(d, q, key, v, &mut self.room, &mut self.meshes)
        };
        let missing = light_shell.filter(|&i| self.lights[i].is_none());
        let lights = &mut self.lights;
        if !relight && missing.is_none() && pending.is_none() {
            room();
            return;
        }
        let bake = relight.then(|| self.fields.prepare(q, &v.venue));
        // Borrow the survey without sending its Rc to another thread. Finish
        // all independent uploads before flags, shadows or afterimages read them.
        rayon::in_place_scope(|scope| {
            if let Some(survey) = pending.as_deref() {
                scope.spawn(move |_| horizon.build(d, q, table, landscape, survey));
            }
            if let Some(bake) = bake {
                scope.spawn(move |_| bake());
            }
            if let Some(shell) = missing {
                scope.spawn(move |_| lights[shell] = Some(Self::prism_field(d, shell)));
            }
            room();
        });
        self.lamps_revision = v.venue.lamps_revision;
    }

    /// Bring the simulated water up to the picture's instant.
    fn prepare_water(&mut self, v: &View) -> Result<()> {
        let Some((l, fraction)) = v.liquid.as_ref().filter(|_| self.water_supported) else {
            self.water = None;
            self.probe = None;
            return Ok(());
        };
        let tier = usize::from(self.reflections.max(self.shadows).min(3));
        let drops = fluid::DROPS[tier];
        let rebuilt = self
            .water
            .as_ref()
            .is_none_or(|w| !w.fits(v.scene_id, l, drops));
        if rebuilt {
            let actor = l.model();
            let a = &self.wardrobe.actors()[actor];
            let (mut vertices, mut indices) = a.mesh(&self.costumes)?;
            let mut parts = a.parts.clone();
            crate::wardrobe::satin::fit(&mut vertices, &mut indices, &mut parts)?;
            a.fit_forearms(&mut vertices);
            self.water = Some(fluid::Fluid::new(
                &self.device,
                drops,
                actor,
                (&vertices, &indices, &parts),
                [&self.frame[STAGE], &self.frame[0]],
            ));
        }
        let water = self.water.as_mut().unwrap();
        let reset = water.advance(
            &self.device,
            &self.queue,
            &self.wardrobe,
            v.scene_id,
            l,
            self.live,
        );
        water.focus(&self.device, &self.queue, &self.wardrobe, l, *fraction);
        if (rebuilt || reset) && let Some(probe) = &mut self.probe {
            probe.refresh();
        }
        if self.probe.is_none() {
            self.probe = Some(probe::Probe::new(
                &self.device,
                &self.pipelines,
                &self.lighting,
                &self.skin,
                [
                    (&self.light_depth, &self.lighting.basin),
                    (&self.valley_depth, &self.spectrum.view),
                ],
                self.is_ultra(),
            ));
        }
        Ok(())
    }

    fn render(&mut self, mut v: View, output: &gpu::TextureView, read: bool) -> Result<()> {
        let mezzanine = if v.depth == dream_layers::Depth::Hotel && v.environment.mezzanine {
            crate::mezzanine::HEIGHT
        } else {
            0.
        };
        let light_shell = if !v.dark && mezzanine == 0. {
            use dream_layers::SceneStyle;
            match v.room_style {
                None => Some(0),
                Some(SceneStyle::Rail) => Some(1),
                Some(SceneStyle::Conservatory) => Some(2),
                Some(SceneStyle::Pavilion) => None,
            }
        } else {
            None
        };
        self.prepare_scene(&v, light_shell);
        // Whoever the player can reach in the street has a body of their own.
        let met = if mezzanine == 0. && v.visitors.is_empty() {
            let player = v.wearer.map_or(xz(v.camera.p, v.camera.eye), |w| w.eye);
            let player = v.bend.unmap(player).unwrap_or(player);
            self.horizon
                .life
                .meet(&self.queue, &self.wardrobe, player, v.time)
        } else {
            vec![]
        };
        self.prepare_portraits(&mut v, &met);
        self.prepare_water(&v)?;
        let t = &mut self.targets;
        let d = &self.device;
        let q = &self.queue;
        let mut vp = Mat4::from_scale(glam::vec3(v.zoom, v.zoom, 1.)) * v.camera.matrix(t.w, t.h);
        let mut eye = xz(v.camera.p, v.camera.eye);
        let mut grip = glam::Quat::from_euler(
            glam::EulerRot::YXZ,
            v.camera.yaw,
            v.camera.pitch,
            v.camera.roll,
        );
        if !v.climbing && v.bend.bend[2] != 0. {
            grip = v.bend.orientation(eye) * grip;
            let mapped = v.bend.point(eye);
            // Inverse tangent isometry. Authoring, locomotion, contacts and
            // local gravity all live in the same intrinsic coordinates.
            vp = vp
                * Mat4::from_translation(eye)
                * Mat4::from_quat(v.bend.orientation(eye).conjugate())
                * Mat4::from_translation(-mapped);
            eye = mapped;
        }
        // Bring the eyepiece out of the sightline before the projection
        // tightens. The camera origin, tool actions and aim stay in world space.
        let lower = ((v.lens_power - 1.) / 0.36).clamp(0., 1.);
        let handheld = if let Some((held, stride, pace)) = v.hand
            && v.lens_focus <= 0.
            && lower < 1.
        {
            held.draw(
                &mut v.foreground,
                Mat4::from_rotation_translation(grip, eye)
                    * Mat4::from_translation(-Vec3::Y * (lower * lower * 0.72)),
                v.time,
                stride,
                pace,
            )
        } else {
            Vec4::ZERO
        };
        if let Some(normal_map) = v.basin.as_deref() {
            q.write_texture(
                self.basin.as_image_copy(),
                cast_slice(normal_map),
                gpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * crate::basin::N as u32),
                    rows_per_image: None,
                },
                self.basin.size(),
            );
        }
        let cut_flags = u32::from(v.dark)
            | (u32::from(mezzanine != 0.) << 1)
            | (u32::from(v.bend.bend[2] != 0.) << 2);
        let step = t.temporal.advance(
            vp,
            eye,
            grip * Vec3::NEG_Z,
            (v.scene_id, v.venue.seed, cut_flags),
            v.lens_focus <= 0.,
            (t.w, t.h),
        );
        let steady = vp;
        let vp = temporal::shifted(vp, step.jitter);
        let plane = looking_glass(&v.venue.room, eye, vp, v.preferred_mirror);
        horizon::water::disturbance(q, &self.lighting.river_columns, v.disturbance.as_deref());
        // An ordinary edit reprojects the last exposure in its own world.
        // A deliberate threshold can also carry the outgoing colours and
        // depth. Rebase those rays on the arrival camera exactly once. The
        // two rooms do not share coordinates, actors or a simulation clock.
        let current = Negative {
            inverse: steady.inverse(),
            eye,
            layer: v.scene_id,
            seed: v.venue.seed,
            clock: v.flux.state[2],
            serial: v.flux.serial,
        };
        let trail = t.history.advance(
            current,
            &mut v.flux,
            v.lens_focus <= 0.,
            v.transition_from,
            v.transition,
            v.returning,
        );
        let past = trail.past.unwrap_or(current);
        let lens = if self.raw {
            Lens {
                prism: 0.,
                stars: 0.,
                bloom: 0.,
                grain: 0.,
                ..Lens::default()
            }
        } else {
            v.environment.lens
        };
        let loose = dispersion(
            v.depth as u8 as f32,
            v.flux.state[0].max(v.transition),
            v.tension,
        );
        let prism = (lens.prism * loose).min(4.5);
        // A photograph looks through the lens of the camera in the room.
        let glass = if v.lens_focus > 0. {
            0.
        } else {
            v.environment.lens.glass(self.anamorphic)
        };
        // Its flare takes the place of the stars that a spherical iris draws.
        let stars = if glass > 0. { 0. } else { lens.stars };
        // People leave traces of light behind once the dream is strained.
        let strained = ((v.tension - 0.5) * 0.9).max(v.transition).clamp(0., 1.);
        let unreal = strained.max(lens.prism).min(1.);
        let elapsed = (v.flux.state[2] - t.read_at).clamp(0., 0.25);
        t.read_at = v.flux.state[2];
        let reading = step.fresh.max(1. - (-2.6 * elapsed).exp());
        // Nobody focuses on one thing while running.
        let pace = step.travelled / elapsed.max(1e-3);
        let focus = if (self.reflections >= 2 || glass > 0.) && v.lens_focus <= 0. {
            1. - ((pace - 2.4) / 1.4).clamp(0., 1.)
        } else {
            0.
        };
        let mut spots = [practicals::Spot::zeroed(); practicals::SPOTS];
        if let Some(tool) =
            practicals::Spot::from_hand(&v, Mat4::from_rotation_translation(grip, eye))
        {
            spots[0] = tool;
        }
        let flags = Frame {
            before: step.before,
            jitter: Vec4::new(0., 0., step.fresh, step.index as f32),
            collar: Vec4::ZERO,
            shoulder: Vec4::ZERO,
            mood: Vec4::new(unreal, reading, 0., focus),
            storm: v.storm,
            practicals: Default::default(),
            spots,
            contact: Vec4::ZERO,
            flux: v.flux.state,
            rewrite: v.flux.anchor,
            past: past.inverse,
            source: past.eye.extend(trail.direction),
            bend: v.bend.bend,
            hinge: v.bend.hinge,
            open_air: v.venue.uncovered.unwrap_or_default(),
            streets: std::array::from_fn(|i| {
                v.foreground.streets.get(i).copied().unwrap_or_default()
            }),
            traffic: std::array::from_fn(|i| {
                v.foreground.traffic.get(i).copied().unwrap_or_default()
            }),
            boulevard: std::array::from_fn(|i| {
                self.horizon.lamps.get(i).copied().unwrap_or_default()
            }),
            burning: std::array::from_fn(|i| std::array::from_fn(|j| v.cast[i * 4 + j].burn_for)),
            clocks: std::array::from_fn(|i| {
                let sample = |id: usize| {
                    let motion = v
                        .cast
                        .get(id)
                        .or_else(|| v.visitors.get(id - CAST).map(|visitor| &visitor.motion));
                    motion.map_or([v.time, -1.], |m| {
                        [m.clock(v.time), m.stasis.map_or(-1., |s| s.time)]
                    })
                };
                let [a, b] = sample(i * 2);
                let [c, d] = sample(i * 2 + 1);
                [a, b, c, d]
            }),
            tears: std::array::from_fn(|i| {
                self.tears[i].sample(
                    &self.wardrobe,
                    i,
                    &v.cast[i],
                    &self.cast[model_id(i)].strike_mesh,
                )
            }),
            sky: horizon::SkyFrame::new(
                &v.environment.sky,
                &v.environment.landscape,
                &self.horizon,
            ),
            scene: [
                match v.room_style {
                    None => 0.,
                    Some(dream_layers::SceneStyle::Rail) => 1.,
                    Some(dream_layers::SceneStyle::Conservatory) => 2.,
                    Some(dream_layers::SceneStyle::Pavilion) => 3.,
                },
                if v.lamp && !v.dark { 1. } else { 0. },
                0.,
                v.transition,
            ],
            clip: Vec4::W,
            silver: plane.unwrap_or(Vec4::W),
            // Use the captured cast for prints as well as the live camera.
            fabric: [
                v.cast[0].hem_since.map_or(0., |t| {
                    let bride_time = v.cast[0].stasis.map_or(v.time, |s| s.time);
                    ((bride_time - t) / 0.41).clamp(0., 1.)
                }),
                v.rain,
                if self.reflections == 0 {
                    -1e6
                } else {
                    v.reflection_y
                },
                mezzanine,
            ],
            vp,
            inv: vp.inverse(),
            eye_time: eye.extend(v.time),
            screen: [
                t.w as f32,
                t.h as f32,
                v.zoom / (29.5_f32.to_radians()).tan(),
                v.flow,
            ],
            weather: [if v.dark { 0. } else { 1. }, v.snow, v.gravity, v.flash],
            handheld,
            hand_color: v
                .hand
                .map_or(Vec3::ZERO, |(h, _, _)| {
                    h.report.spectrum(h.device.as_ref().map_or(0, |d| d.id))
                })
                .extend(v.lens_power),
            impulse: v.radiance.0,
            impulse_color: v
                .radiance
                .1
                .extend(if self.reflections >= 3 || self.shadows >= 3 {
                    1.
                } else {
                    0.
                }),
            fire: v.fire.map_or(Vec4::ZERO, |p| p.extend(1.)),
            focus: [
                v.show.center.x,
                v.show.center.y,
                if v.cast[0].gesture == crate::data::Gesture::Duet {
                    1.
                } else {
                    0.
                },
                v.tension,
            ],
        };
        let sun_changed = self.horizon.sun_changed(flags.sky, v.bend);
        let frost_active = v.frost[0].point.w >= 0. || v.frost[1].point.w >= 0.;
        let frost_changed = match &self.frost_state {
            None => true,
            Some(prev) => {
                let prev_active = prev[0].point.w >= 0. || prev[1].point.w >= 0.;
                (frost_active || prev_active) && bytes_of(prev) != bytes_of(&v.frost)
            }
        };
        if frost_changed {
            q.write_buffer(&self.lighting.frost, 0, bytes_of(&v.frost));
            self.frost_state = Some(v.frost);
        }
        if let Some(traces) = &v.traces {
            q.write_buffer(&self.lighting.traces, 0, bytes_of(&**traces));
        } else if self.printed {
            q.write_buffer(&self.lighting.traces, 0, bytes_of(&crate::game::traces::NONE));
        }
        self.printed = v.traces.is_some();
        let mut views = [flags; VIEWS];
        // Reflections and linked rooms are seen through the moving camera,
        // so only the stage has an offset to undo.
        views[STAGE].jitter.x = step.jitter.x;
        views[STAGE].jitter.y = step.jitter.y;
        if self.reflections > 0 {
            // Use the floor reflection pass on the visited terrace.
            // Keep the blurred reflection on the lean shading path even on Ultra.
            views[0] = flags.reflected(Vec4::new(0., 1., 0., -v.reflection_y), 1., t.rw, t.rh);
            views[0].impulse_color.w = 0.;
        }
        let dream_layer = v.depth != dream_layers::Depth::Hotel;
        let (ww, wh) = if dream_layer {
            ((t.rw / 2).max(1), (t.rh / 2).max(1))
        } else {
            (t.rw, t.rh)
        };
        if let Some(y) = self.horizon.sea {
            views[2] = flags.reflected(Vec4::new(0., 1., 0., -y), 3., ww, wh);
            if dream_layer {
                views[2].impulse_color.w = 0.;
            }
        }
        if let Some(p) = plane {
            views[1] = flags.reflected(p, 2., t.rw, t.rh);
            views[1].impulse_color.w = 0.;
        }
        t.portals
            .prepare(d, q, &self.pipelines, &v.environment.portals, &mut views);
        // Children must finish before their parent samples them. Keep the
        // primary camera at STAGE for the shadow atlas, print and flux history.
        let passes: Vec<usize> = [0, 1, 2, DEEP, 4, 5, STAGE]
            .into_iter()
            .filter(|&i| match i {
                0 => self.reflections > 0,
                1 => plane.is_some(),
                2 => self.horizon.sea.is_some(),
                STAGE => true,
                _ => t.portals.cut(i).is_some(),
            })
            .collect();
        let shafts = practicals::standing(&v, |bounds| {
            passes
                .iter()
                .copied()
                .any(|i| i != 2 && venue::Frustum::new(&views[i], None).sees_beam(bounds))
        });
        for view in &mut views {
            view.spots[1..].copy_from_slice(&shafts);
        }
        // Someone behind the camera can still walk through a visible beam.
        let shades = |body: Vec3| shafts.iter().any(|s| s.reaches(body));
        q.write_buffer(
            &self.exposure,
            0,
            cast_slice(&[
                if matches!(
                    self.format,
                    gpu::TextureFormat::Bgra8UnormSrgb | gpu::TextureFormat::Rgba8UnormSrgb
                ) {
                    0.
                } else {
                    1_f32
                },
                v.tension,
                v.lens_focus,
                lens.grain,
                prism,
                stars,
                lens.bloom,
                lens.contrast,
                lens.style as u8 as f32,
                if v.returning { -1. } else { 1. },
                if self.reflections >= 3 || self.shadows >= 3 {
                    1.
                } else {
                    0.
                },
                if self.aperture_subframe { 1. } else { 0. },
                if self.raw { 0. } else { 1. },
                glass,
                glass * if self.raw { 1. } else { 0.5 + 0.5 * lens.stars },
                0.,
            ]),
        );
        if v.lens_focus <= 0. && (step.fresh >= 1. || self.scene_id != Some(v.scene_id)) {
            self.momentum.forget();
        }
        let mut palette = [[Mat4::IDENTITY; PALETTE]; CAST + VISITORS];
        let mut visible = Vec::with_capacity(CAST + v.visitors.len());
        let mut centers = [Vec3::ZERO; CAST + VISITORS];
        let show_echoes = strained > 0. && v.lens_focus <= 0.;
        if show_echoes {
            self.echoes.begin(v.time);
        } else if v.lens_focus <= 0. {
            self.echoes.clear();
        }
        let eyes = |id: usize| {
            self.portraits.slots[id]
                .as_ref()
                .map_or_else(|| self.wardrobe.eyes(id), |face| face.eyes)
        };
        for (id, bones) in palette[..CAST].iter_mut().enumerate() {
            if !v.present[id] {
                continue;
            }
            let m = v.cast[id];
            centers[id] = xz(m.pos, m.floor + 1.);
            let in_frame = passes.iter().copied().any(|i| {
                if i == 2 {
                    return false;
                }
                let clip = views[i].vp * centers[id].extend(1.);
                clip.w >= -1.8 && clip.x.abs() <= clip.w + 2.7 && clip.y.abs() <= clip.w + 2.7
            });
            if !in_frame && !shades(centers[id]) {
                continue;
            }
            let support = crate::wardrobe::footing(m.pos).max(m.floor);
            let mut pose = self
                .wardrobe
                .sample_at(id, &m, v.time, v.show, support, eyes(id));
            if v.lens_focus <= 0. {
                self.momentum
                    .carry(&self.wardrobe, id, &m, v.time, &mut pose);
            }
            pose.place_instance(id, &m, m.floor.max(crate::wardrobe::footing(m.pos)));
            *bones = pose.bones;
            m.send_face(bones);
            v.accessorize(id, &pose, &self.cast[model_id(id)].seams);
            if show_echoes {
                self.echoes
                    .actor(id, &mut v, &pose, &self.cast[model_id(id)].surface);
            }
            visible.push(id);
        }
        debug_assert!(v.visitors.len() <= VISITORS);
        for (index, visitor) in v.visitors.iter().take(VISITORS).enumerate() {
            let id = CAST + index;
            let m = visitor.motion;
            // Preserve the clip and costume as a guest walks out of the upper room.
            if flags.fabric[3] > 0. && !crate::mezzanine::visible(index, visitor) {
                continue;
            }
            let center = visitor.frame.transform_point3(xz(m.pos, m.floor + 1.));
            centers[id] = center;
            if !passes.iter().copied().any(|i| {
                if i == 2 {
                    return false;
                }
                let clip = views[i].vp * center.extend(1.);
                clip.w >= -1.8 && clip.x.abs() <= clip.w + 2.7 && clip.y.abs() <= clip.w + 2.7
            }) && !shades(center)
            {
                continue;
            }
            let mut pose = self
                .wardrobe
                .sample_at(id, &m, v.time, Default::default(), m.floor, eyes(id));
            self.momentum
                .carry(&self.wardrobe, id, &m, v.time, &mut pose);
            pose.place_instance(id, &m, m.floor);
            palette[id] = pose.bones.map(|b| visitor.frame * b);
            m.send_face(&mut palette[id]);
            v.foreground.moving(
                Shape::Plane,
                visitor.frame
                    * geometry::at(xz(m.pos, m.floor + 0.012), m.yaw)
                    * Mat4::from_scale(Vec3::new(1.22, 1., 1.5)),
                geometry::SHADOW,
                [0., 0., 0., -1.],
            );
            visible.push(id);
        }
        let mut worn = [[false; PIECES]; CAST + VISITORS];
        let mut fading = [false; CAST + VISITORS];
        for p in &met {
            let (id, m) = (p.slot, &p.motion);
            let feet = xz(m.pos, m.floor);
            let fold =
                Mat4::from_rotation_translation(v.bend.orientation(feet), v.bend.point(feet))
                    * Mat4::from_translation(-feet);
            (worn[id], fading[id]) = (p.worn, p.fading());
            centers[id] = fold.transform_point3(feet + Vec3::Y);
            palette[id] = if let Some((bicycle, crank, turn)) = p.ride {
                let bones = self.wardrobe.ride(id, crank, turn, v.time);
                bones.map(|b| fold * bicycle * b)
            } else {
                let mut pose =
                    self.wardrobe
                        .sample_at(id, m, v.time, Default::default(), m.floor, eyes(id));
                self.momentum
                    .carry(&self.wardrobe, id, m, v.time, &mut pose);
                pose.place_instance(id, m, m.floor);
                pose.bones.map(|b| fold * b)
            };
            m.send_face(&mut palette[id]);
            let hides = self.cast[model_id(id)].outfit.as_ref().map(|o| o.hides);
            p.sign(&mut palette[id], &hides.unwrap_or_default());
            visible.push(id);
        }
        if let Some(w) = v.wearer.filter(|_| mezzanine == 0.) {
            let worn = self.wardrobe.wear(&w, v.time);
            palette[WEARER] = worn.bones;
            centers[WEARER] = worn.bones[1].transform_point3(Vec3::Y);
            if eye.distance(w.eye) < 0.2 {
                views[STAGE].collar = worn.collar.extend(1.);
                views[STAGE].shoulder = worn.shoulder.extend(f32::from(u8::from(w.armed)));
            }
            visible.push(WEARER);
        }
        let mut posed = [None; CAST + VISITORS];
        let mut grain_posed = [None; CAST + VISITORS];
        let caught = flags.fabric[0] > 0.;
        let show_grains = !v.dark && (unreal > 0. || v.flux.state[0] > 0.);
        for &id in &visible {
            let model = &self.cast[model_id(id)];
            posed[id] = if id == 0 {
                model.joints.posed_bride(&palette[id], caught)
            } else {
                model.joints.posed(&palette[id])
            };
            if show_grains {
                grain_posed[id] = model.grain_joints.posed(&palette[id]);
            }
        }
        if show_echoes {
            self.echoes.finish(&mut v, strained);
        }
        let people = visible.iter().max().map_or(0, |id| id + 1);
        q.write_buffer(&self.skin, 0, cast_slice(&palette[..people]));
        // Someone who was out of sight, or whose slot changed hands, has no
        // last position to move from. Cuts and photographs discard history.
        if step.fresh >= 1. {
            q.write_buffer(&self.skin, PALETTES, cast_slice(&palette[..people]));
        } else {
            self.last_palette
                .resize(CAST + VISITORS, [Mat4::ZERO; PALETTE]);
            for (last, now) in self.last_palette.iter_mut().zip(&palette).take(people) {
                if last[0].w_axis.distance_squared(now[0].w_axis) > 0.25 {
                    *last = *now;
                }
            }
            q.write_buffer(
                &self.skin,
                PALETTES,
                cast_slice(&self.last_palette[..people]),
            );
        }
        if v.lens_focus <= 0. {
            self.last_palette
                .resize(CAST + VISITORS, [Mat4::ZERO; PALETTE]);
            self.last_palette.fill([Mat4::ZERO; PALETTE]);
            for &id in &visible {
                self.last_palette[id] = palette[id];
            }
        }
        let veiled = visible.contains(&0);
        if veiled {
            let bride = palette[0][0].w_axis;
            let near = |id: &&usize| palette[**id][0].w_axis.distance(bride) < 1.2;
            let limbs: Vec<_> = visible
                .iter()
                .filter(near)
                .flat_map(|&id| {
                    let (limbs, bones) = (&self.cast[model_id(id)].limbs, &palette[id]);
                    limbs.iter().filter_map(move |l| l.solid(bones))
                })
                .collect();
            let points = self.tulle.follow(&v, &palette[0], &limbs);
            q.write_buffer(&self.skin, VEIL, cast_slice(&points));
        }
        // Preserve suspended dream layers' moving meshes across layer swaps,
        // while still evicting retired movers in the active scene immediately.
        if v.lens_focus <= 0. && self.scene_id != Some(v.scene_id) {
            let incoming = self
                .suspended_movers
                .iter()
                .rposition(|(s, _)| *s == v.scene_id)
                .and_then(|pos| self.suspended_movers.remove(pos));
            if let Some(old_scene) = self.scene_id {
                let outgoing: BTreeMap<_, _> = self
                    .meshes
                    .extract_if(.., |k, _| matches!(k, Shape::Moving(..)))
                    .collect();
                if !outgoing.is_empty() {
                    if self.suspended_movers.len() >= MAX_CACHED_MOVER_SCENES {
                        self.suspended_movers.pop_front();
                    }
                    self.suspended_movers.push_back((old_scene, outgoing));
                }
            }
            if let Some((_, cached)) = incoming {
                self.meshes.extend(cached);
            }
            self.scene_id = Some(v.scene_id);
        }
        retain_movers(&mut self.meshes, &v.foreground, v.lens_focus);
        self.foreground
            .upload(d, q, &mut self.meshes, &v.foreground);
        let atlas = practicals::Atlas::new(self.shadows);
        let (lights, contact) = practicals::lighting(
            &v,
            eye,
            atlas,
            |key| {
                self.meshes[&mesh_key(key)]
                    .design
                    .as_deref()
                    .expect("uploaded design")
            },
            |source| {
                passes
                    .iter()
                    .copied()
                    .any(|i| i != 2 && venue::Frustum::new(&views[i], None).sees_light(source))
            },
        );
        let mut cmd = d.create_command_encoder(&gpu::CommandEncoderDescriptor {
            label: Some("Hotel"),
        });
        // Rays run straight, and one frame of them is too coarse to print.
        let rays_enabled = self.reflections >= 2 && v.bend.bend[2] == 0. && mezzanine == 0.;
        if !rays_enabled
            && let Some(scene) = &mut self.rays
            && scene.drop_canvas()
        {
            self.common = self.lighting.groups(
                d,
                &self.pipelines.common,
                &self.frame,
                &self.skin,
                (&self.light_depth, &self.lighting.basin, None),
                flags.impulse_color.w > 0.5,
            );
        }
        let mut rays = self
            .rays
            .as_mut()
            .filter(|_| rays_enabled && v.lens_focus <= 0.);
        if let Some(scene) = &mut rays {
            let limbs = |id: usize| {
                let bones = &palette[id];
                let limbs = &self.cast[model_id(id)].limbs;
                limbs.iter().map(move |l| {
                    let (at, tint) = l.posed(bones);
                    (at, tint, l.mask(id))
                })
            };
            // Water passes most light on, but it still stands on the floor.
            let poured = self.water.as_ref().zip(v.liquid.as_ref());
            let poured = poured.and_then(|(w, (l, _))| Some((w.stands(l)?, l.model())));
            let clear = poured.iter().flat_map(|(bones, model)| {
                let limbs = self.cast[*model].limbs.iter();
                let tint = Vec3::new(0.62, 0.78, 0.80);
                limbs.map(move |l| (l.posed(bones).0, tint, rays::SEEN | rays::SHADES))
            });
            scene.build(
                (d, q),
                &mut cmd,
                (v.scene_id, v.revision, v.venue.revision),
                [&self.room, &self.foreground],
                &mut self.meshes,
                visible.iter().flat_map(|&id| limbs(id)).chain(clear),
                v.time,
            );
            scene.light(
                q,
                (v.scene_id, v.venue.lamps_revision),
                v.dark,
                &v.venue.lamps,
                [&self.room, &self.foreground],
            );
            if scene.fit(
                d,
                &self.frame[STAGE],
                &self.lighting.fields,
                (&t.depth, &t.stride),
                (t.w, t.h),
                &self.lighting.sampler,
            ) {
                self.common = self.lighting.groups(
                    d,
                    &self.pipelines.common,
                    &self.frame,
                    &self.skin,
                    (&self.light_depth, &self.lighting.basin, scene.lit()),
                    flags.impulse_color.w > 0.5,
                );
            }
            views[STAGE].mood.z = 1.;
        }
        for &i in &passes {
            views[i].practicals = lights;
            views[i].contact = contact;
            q.write_buffer(&self.frame[i], 0, bytes_of(&views[i]));
        }
        if !v.points.is_empty() {
            let bytes = cast_slice(&v.points);
            if bytes.len() as u64 > self.sparks.size() {
                self.sparks = storage(
                    d,
                    "Afterglow",
                    Use::VERTEX,
                    bytes.len().next_power_of_two() as u64,
                );
            }
            q.write_buffer(&self.sparks, 0, bytes);
        }
        let mut times = gpu_profile::Passes::new(self.gpu_profile.as_mut(), &mut cmd);
        if self.horizon.sea.is_some() {
            self.spectrum.evolve(&mut cmd, q, v.flow, &mut times);
        }
        if trail.refresh {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Last instant before a rewrite"),
                timestamp_writes: times.render("imprint"),
                color_attachments: &[attachment(&t.memory)],
                ..Default::default()
            });
            r.set_pipeline(&self.pipelines.imprint);
            r.set_bind_group(0, &t.optical[0], &[]);
            r.draw(0..3, 0..1);
        }
        let hotel_portals = v.room_style.is_none()
            && mezzanine == 0.
            && v.bend.bend[2] == 0.
            && v.venue.portals_intact();
        let draw_cast_for = |r: &mut gpu::RenderPass,
                             pass: usize,
                             view: &Frame,
                             portals: &portals::Portals,
                             frustum: &venue::Frustum,
                             ordered: &[usize],
                             solid_pipe: Option<&gpu::RenderPipeline>,
                             alpha_pipe: &gpu::RenderPipeline,
                             soft: bool,
                             skip_minor: bool,
                             use_lod: bool| {
            let view_eye = view.eye_time.truncate();
            let zoom_norm = 1.7675 / view.screen[2].max(0.1);
            let ultra_lod = view.impulse_color.w > 0.5;
            let unified = solid_pipe.is_some_and(|p| std::ptr::eq(p, alpha_pipe));
            let mut active_solid: Option<bool> = None;
            if unified {
                r.set_pipeline(alpha_pipe);
            }
            for &id in ordered {
                let bounds = posed[id];
                if bounds.is_none()
                    && pass > STAGE
                    && !portals.sees(pass, view, centers[id])
                {
                    continue;
                }
                if !frustum.sees_skin(bounds) {
                    continue;
                }
                let model = &self.cast[model_id(id)];
                let inside = frustum.contains_skin(bounds);
                let far = view_eye.distance(centers[id]);
                let eff_dist = far * zoom_norm;
                let mut v_bound = None;
                let mut active_idx: Option<u8> = None;
                let i = id as u32;
                for part in &model.parts {
                    let skip = if soft { Finish::Solid } else { Finish::Soft };
                    if part.finish == skip || (skip_minor && part.minor) {
                        continue;
                    }
                    let solid = part.solid_opaque && !fading[id];
                    // A lock of hair has no fringe to leave behind.
                    if solid_pipe.is_none() && (solid || part.finish == Finish::Frayed) {
                        continue;
                    }
                    let (idx_slot, base_range) = if use_lod {
                        if eff_dist > if ultra_lod { 9.0 } else { 5.0 } {
                            (3u8, &part.far)
                        } else {
                            (2u8, &part.lod)
                        }
                    } else if part.finish == Finish::Frayed {
                        (0u8, &part.full)
                    } else if eff_dist > 20.0 {
                        if part.minor {
                            continue;
                        }
                        (3u8, &part.far)
                    } else if eff_dist > 10.0 {
                        match part.kind {
                            reflections::SkinKind::Eye => (1u8, &part.mid),
                            reflections::SkinKind::Brow | reflections::SkinKind::Lash => {
                                continue;
                            }
                            _ => (2u8, &part.lod),
                        }
                    } else if eff_dist > 5.0 {
                        if part.kind == reflections::SkinKind::Lash {
                            continue;
                        }
                        (1u8, &part.mid)
                    } else {
                        (0u8, &part.full)
                    };
                    if base_range.is_empty() {
                        continue;
                    }
                    if !inside {
                        let part_bounds = if id == 0 {
                            part.joints.posed_bride(&palette[id], caught)
                        } else {
                            part.joints.posed(&palette[id])
                        };
                        if !frustum.sees_skin(part_bounds) {
                            continue;
                        }
                    }
                    if !unified && active_solid != Some(solid) {
                        r.set_pipeline(solid_pipe.filter(|_| solid).unwrap_or(alpha_pipe));
                        active_solid = Some(solid);
                    }
                    let (vertices, material) = self.portraits.dress(id, model, part);
                    if v_bound != Some(vertices) {
                        r.set_vertex_buffer(0, vertices.slice(..));
                        v_bound = Some(vertices);
                    }
                    if active_idx != Some(idx_slot) {
                        let idx = match idx_slot {
                            0 => &model.indices,
                            1 => &model.mid_indices,
                            2 => &model.lod_indices,
                            _ => &model.far_indices,
                        };
                        r.set_index_buffer(idx.slice(..), gpu::IndexFormat::Uint16);
                        active_idx = Some(idx_slot);
                    }
                    r.set_bind_group(1, material, &[]);
                    let range = match part.finish {
                        Finish::Frayed if !use_lod => {
                            let far_hair = far / view.screen[2].max(0.1);
                            // Past this a frayed edge is finer than a pixel.
                            if soft && far_hair > 4.5 {
                                continue;
                            }
                            thin(base_range, far_hair)
                        }
                        _ => base_range.clone(),
                    };
                    r.draw_indexed(range, 0, i..i + 1);
                }
                let seen = |o: &&Outfit| inside || frustum.sees_skin(o.joints.posed(&palette[id]));
                if let Some(outfit) = model
                    .outfit
                    .as_ref()
                    .filter(|_| !soft && worn[id] != [false; PIECES])
                    .filter(|_| fading[id] || solid_pipe.is_some())
                    .filter(seen)
                {
                    if !unified {
                        r.set_pipeline(solid_pipe.filter(|_| !fading[id]).unwrap_or(alpha_pipe));
                        active_solid = Some(!fading[id]);
                    }
                    r.set_bind_group(1, &outfit.material, &[]);
                    outfit.draw(r, id, worn[id], use_lod || eff_dist > 4.);
                }
            }
        };
        // Depth of the stage, with the strides since the last frame and the polish of
        // the room beside it. The vertices weigh far more than the pixels here, so all
        // of it takes a single trip through them.
        let p = &self.pipelines;
        let stage_depth = |cmd: &mut gpu::CommandEncoder,
                           times: &mut gpu_profile::Passes,
                           t: &Targets,
                           view: &Frame,
                           frustum: &venue::Frustum,
                           ordered: &[usize]| {
            let mut z = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Stage depth"),
                timestamp_writes: times.render("stage_z"),
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: &t.stride,
                    resolve_target: None,
                    depth_slice: None,
                    ops: gpu::Operations {
                        // Out of range: follow the depth buffer instead.
                        load: gpu::LoadOp::Clear(gpu::Color {
                            r: 9.,
                            ..gpu::Color::BLACK
                        }),
                        store: gpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(gpu::Operations {
                        load: gpu::LoadOp::Clear(1.),
                        store: gpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            z.set_bind_group(0, &self.common[STAGE], &[]);
            z.set_bind_group(1, &t.blank, &[]);
            // The room comes after the town, and keeps its polish where they touch.
            z.set_pipeline(&p.still);
            self.horizon.draw_depth(&mut z, frustum, false);
            // Only rays ask for the polish.
            let room: &gpu::RenderPipeline = if view.mood.z > 0. { &p.gloss } else { &p.still };
            for batch in [&self.room, &self.foreground] {
                batch.depth_prepass(&mut z, &self.meshes, frustum, None, room, room);
            }
            // Fringes stride along, but leave their depth to the colour pass.
            for (solid, alpha) in [
                (Some(&p.skin_stride_solid), &p.skin_stride_core),
                (None, &p.skin_stride),
            ] {
                draw_cast_for(
                    &mut z, STAGE, view, &t.portals, frustum, ordered, solid, alpha, false, false,
                    false,
                );
            }
        };
        // When ray tracing is active and no portal pass shares `t.depth`, run
        // stage_z -> rays.cast() BEFORE shadow and floor reflection
        // passes so Metal can overlap RT/compute work with shadow/floor raster
        // (passes 0..STAGE bind `untraced` and use `t.reflection_depth`).
        let pre_cast_stage = views[STAGE].mood.z > 0. && !passes.iter().any(|&p| p > STAGE);
        if pre_cast_stage {
            let view = &views[STAGE];
            let frustum = if hotel_portals {
                venue::Frustum::with_hotel_portals(view, None, v.venue.partition_closed, false)
            } else {
                venue::Frustum::new(view, None)
            };
            let view_eye = view.eye_time.truncate();
            let mut ordered = visible.clone();
            ordered.sort_by(|&a, &b| {
                centers[a]
                    .distance_squared(view_eye)
                    .total_cmp(&centers[b].distance_squared(view_eye))
            });
            let own = &self.cast[model_id(WEARER)].joints;
            if view.collar.w > 0. && !own.in_own_view(&palette[WEARER], &frustum) {
                ordered.retain(|&id| id != WEARER);
            }
            stage_depth(&mut cmd, &mut times, t, view, &frustum, &ordered);
            if let Some(rays) = rays.as_mut() {
                rays.cast(
                    &mut cmd,
                    &mut times,
                    flags.impulse_color.w > 0.5,
                    views[STAGE].jitter.z >= 1.0,
                );
            }
        }
        {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Shadow silhouettes"),
                timestamp_writes: times.render("shadow"),
                color_attachments: &[],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: &self.light_depth,
                    depth_ops: Some(gpu::Operations {
                        load: gpu::LoadOp::Clear(1.),
                        store: gpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            let key_frustum = venue::Frustum::key_shadow();
            self.light_cameras.key(&mut r, atlas);
            r.set_pipeline(&self.pipelines.object_shadow);
            r.set_bind_group(0, &self.depth_bindings, &[]);
            self.room
                .draw(&mut r, &self.meshes, Casters::Room, Some(&key_frustum));
            self.foreground.draw(
                &mut r,
                &self.meshes,
                Casters::Foreground,
                Some(&key_frustum),
            );
            let actors = |r: &mut gpu::RenderPass, view: Option<&venue::Frustum>| {
                r.set_pipeline(&self.pipelines.cast_shadow);
                for &id in &visible {
                    if view.is_some_and(|f| !f.sees_skin(posed[id])) {
                        continue;
                    }
                    let model = &self.cast[model_id(id)];
                    r.set_vertex_buffer(0, model.vertices.slice(..));
                    let d2 = centers[id].distance_squared(eye);
                    if d2 > 144. && model.far_count > 0 {
                        r.set_index_buffer(model.far_indices.slice(..), gpu::IndexFormat::Uint16);
                        r.draw_indexed(0..model.far_count, 0, id as u32..id as u32 + 1);
                    } else if d2 > 25. && model.lod_count > 0 {
                        r.set_index_buffer(model.lod_indices.slice(..), gpu::IndexFormat::Uint16);
                        r.draw_indexed(0..model.lod_count, 0, id as u32..id as u32 + 1);
                    } else if d2 > 6.25 && model.mid_count > 0 {
                        r.set_index_buffer(model.mid_indices.slice(..), gpu::IndexFormat::Uint16);
                        r.draw_indexed(0..model.mid_count, 0, id as u32..id as u32 + 1);
                    } else {
                        r.set_index_buffer(model.indices.slice(..), gpu::IndexFormat::Uint16);
                        // Hair is the last part. Shadows are too soft to show
                        // every lock of it.
                        let hair = &model.parts.last().unwrap().full;
                        r.draw_indexed(0..thin(hair, 4.4).end, 0, id as u32..id as u32 + 1);
                    }
                    if let Some(outfit) = &model.outfit {
                        outfit.draw(r, id, worn[id], true);
                    }
                }
            };
            actors(&mut r, Some(&key_frustum));
            let nearby = lights[..2]
                .iter()
                .take_while(|l| l.center.w > 0.)
                .map(|l| self.room.near_lamp(l.center, v.bend))
                .collect::<Vec<_>>();
            self.light_cameras
                .draw(q, &mut r, &views[STAGE], atlas, |r, frustum| {
                    r.set_pipeline(&self.pipelines.object_shadow);
                    use practicals::ShadowView;
                    let (scene, frustum) = match frustum {
                        ShadowView::Ground => {
                            self.room.draw(r, &self.meshes, Casters::Designs, None);
                            self.foreground
                                .draw(r, &self.meshes, Casters::Designs, None);
                            return;
                        }
                        ShadowView::Bulb(index, f) => (&nearby[index], f),
                        ShadowView::Beam(f) => (&self.room, f),
                    };
                    scene.colour(r, &self.meshes, false, frustum);
                    self.foreground.colour(r, &self.meshes, false, frustum);
                    actors(r, Some(frustum));
                });
        }
        self.horizon.shadow(
            &mut cmd,
            &self.valley_depth,
            sun_changed,
            &self.pipelines.valley_shadow,
            &self.depth_bindings,
            &mut times,
        );
        let standing = shafts.iter().filter(|s| s.lit()).count() as u32;
        let haze = |r: &mut gpu::RenderPass, air: &gpu::BindGroup| {
            r.set_pipeline(&self.pipelines.beam_haze);
            r.set_bind_group(0, air, &[]);
            r.set_bind_group(1, &self.beam_shade, &[]);
            r.draw(0..3, 0..1);
        };
        // Actor poses, shadows, afterimages and light selection above must still
        // see every camera, even when no pixel will read its colour target.
        let receivers =
            [&self.room, &self.foreground].map(|i| &i.groups.as_ref().unwrap().receivers);
        let horizon_pipeline = self
            .horizon
            .pipeline(&self.pipelines, !v.foreground.streets.is_empty());
        // The room behind a depth pass, one shader for each `DrawTier`.
        let solid_pipes = |lit: usize| {
            let p = &self.pipelines;
            [
                p.opaque[lit].get(),
                p.covered[lit].get(),
                p.core_floor[lit].get(),
                p.core_arch[lit].get(),
                p.core_carpet[lit].get(),
                p.core_wall[lit].get(),
            ]
        };
        if let (Some(water), Some(probe)) = (&mut self.water, &mut self.probe) {
            let lit = usize::from(lights[0].center.w > 0. || flags.spots[0].lit());
            let due = probe.due(q, &views[STAGE], water.middle(), self.live);
            for (face, view) in &due {
                let frustum = venue::Frustum::new(view, None);
                let p = &self.pipelines;
                // Without depth first the full room shader ran for every layer
                // of the room, which cost as much as the stage itself.
                let mut z = probe.measure(&mut cmd, &mut times);
                z.set_bind_group(0, &probe.common[*face], &[]);
                z.set_bind_group(1, &t.blank, &[]);
                for batch in [&self.room, &self.foreground] {
                    let pipe = &p.room_depth_solid;
                    batch.depth_prepass(&mut z, &self.meshes, &frustum, None, pipe, pipe);
                }
                drop(z);
                let mut r = probe.expose(&mut cmd, *face, &mut times);
                r.set_bind_group(0, &probe.common[*face], &[]);
                r.set_bind_group(1, &t.blank, &[]);
                for batch in [&self.room, &self.foreground] {
                    let pipes = solid_pipes(lit);
                    batch.colour_opaque(&mut r, &self.meshes, &frustum, None, pipes, pipes);
                }
                r.set_pipeline(horizon_pipeline);
                r.set_bind_group(0, &probe.valley[*face], &[]);
                self.horizon.draw(&mut r, &frustum, p, false);
                r.set_bind_group(0, &probe.common[*face], &[]);
                r.set_pipeline(&p.skin[lit]);
                for &id in visible.iter().filter(|&&id| frustum.sees_skin(posed[id])) {
                    let model = &self.cast[model_id(id)];
                    r.set_index_buffer(model.lod_indices.slice(..), gpu::IndexFormat::Uint16);
                    for part in &model.parts {
                        if part.finish == Finish::Soft || part.minor {
                            continue;
                        }
                        let (vertices, material) = self.portraits.dress(id, model, part);
                        r.set_vertex_buffer(0, vertices.slice(..));
                        r.set_bind_group(1, material, &[]);
                        r.draw_indexed(part.lod.clone(), 0, id as u32..id as u32 + 1);
                    }
                }
                r.set_pipeline(&p.sky);
                r.set_bind_group(1, &t.blank, &[]);
                r.draw(0..3, 0..1);
                for batch in [&self.room, &self.foreground] {
                    let pipes = [
                        p.alpha[lit].get(),
                        p.core_alpha[lit].get(),
                        p.optical_alpha[lit].get(),
                        p.shadow_decal.get(),
                        p.pane_alpha[lit].get(),
                        p.crystal_alpha.get(),
                        p.flame_alpha.get(),
                        p.scorch_alpha.get(),
                        p.fire_smoke_alpha.get(),
                        p.surface_fire_alpha.get(),
                        p.tableware_alpha[lit].get(),
                        p.water_alpha[lit].get(),
                    ];
                    batch.colour_alpha(&mut r, &self.meshes, &frustum, None, pipes);
                }
            }
            if !due.is_empty() {
                probe.develop(&mut cmd, &self.pipelines);
            }
            let seen = (&t.hdr, &t.depth, &probe.map, &t.reflection[0]);
            water.fit(d, &self.pipelines, seen);
        }
        for &pass in &passes {
            // Project receivers with the stage camera, then clip in texels
            // of this pass. Reduced quality tiers have smaller targets.
            let view = &views[pass];
            let extent = glam::vec2(view.screen[0], view.screen[1]);
            let window = match pass {
                0 => match reflections::floor(&flags, extent, receivers) {
                    Some(cut) => Some(cut),
                    None => continue,
                },
                1 => match venue::mirror(&flags, [t.rw, t.rh], &self.room, &self.foreground) {
                    Some(cut) => {
                        t.ensure_reflection(
                            d,
                            &self.pipelines,
                            &self.frame,
                            &self.lighting.fields[0],
                            1,
                        );
                        Some(cut)
                    }
                    None => continue,
                },
                2 => match reflections::water(&flags, extent, receivers, &self.horizon.river) {
                    Some(cut) => {
                        t.ensure_waterline(d, &self.pipelines, ww, wh);
                        Some(cut)
                    }
                    None => continue,
                },
                p if p > STAGE => t.portals.cut(p),
                _ => None,
            };
            let stage = pass == STAGE;
            let half = pass < STAGE;
            let colour = match pass {
                0 => &t.floor_mip0,
                1..STAGE => &t.reflection[pass],
                STAGE => &t.fresh,
                _ => t.portals.color(pass),
            };
            let glass = if stage { &t.glass } else { &t.blank };
            let lit = usize::from(
                pass != 2 && (lights[0].center.w > 0. || view.spots.iter().any(|s| s.lit())),
            );
            let floor_only = pass == 0;
            let frustum = if hotel_portals && (stage || floor_only) {
                venue::Frustum::with_hotel_portals(
                    view,
                    window,
                    v.venue.partition_closed,
                    floor_only,
                )
            } else {
                venue::Frustum::new(view, window)
            };
            let floor_opaque = floor_only.then_some(venue::FloorFilter {
                reflection_y: v.reflection_y,
                min_px: if flags.impulse_color.w > 0.5 { 7. } else { 13. },
            });
            let floor_alpha = floor_only.then_some(venue::FloorFilter {
                reflection_y: v.reflection_y,
                min_px: if flags.impulse_color.w > 0.5 {
                    10.
                } else {
                    18.
                },
            });
            // Order visible actors front-to-back for Early-Z rejection in
            // depth, stride, stage, and reflection passes.
            let view_eye = view.eye_time.truncate();
            let mut ordered = visible.clone();
            ordered.sort_by(|&a, &b| {
                centers[a]
                    .distance_squared(view_eye)
                    .total_cmp(&centers[b].distance_squared(view_eye))
            });
            let own = &self.cast[model_id(WEARER)].joints;
            if stage && view.collar.w > 0. && !own.in_own_view(&palette[WEARER], &frustum) {
                ordered.retain(|&id| id != WEARER);
            }
            let draw_cast = |r: &mut gpu::RenderPass,
                             solid_pipe: &gpu::RenderPipeline,
                             alpha_pipe: &gpu::RenderPipeline,
                             soft: bool,
                             skip_minor: bool,
                             use_lod: bool| {
                draw_cast_for(
                    r,
                    pass,
                    view,
                    &t.portals,
                    &frustum,
                    &ordered,
                    Some(solid_pipe),
                    alpha_pipe,
                    soft,
                    skip_minor,
                    use_lod,
                );
            };
            // Run the depth prepass in its own depth-only render pass so TBDR
            // GPUs resolve Early-Z cleanly (and avoid overflowing the tile
            // parameter buffer) before shading opaque walls, cast and particles.
            let depth_view = if pass == 2 {
                &t.waterline_depth
            } else if half {
                &t.reflection_depth
            } else {
                &t.depth
            };
            let has_prepass =
                pass == 2 || self.room.any_covered || self.foreground.any_covered || stage;
            if has_prepass && !stage {
                let mut z = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                    label: Some("Floor depth"),
                    timestamp_writes: times.render(match pass {
                        0 => "floor_z",
                        1 => "mirror_z",
                        2 => "waterline_z",
                        _ => "portal_z",
                    }),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                        view: depth_view,
                        depth_ops: Some(gpu::Operations {
                            load: gpu::LoadOp::Clear(1.),
                            store: gpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                if let Some([x, y, w, h]) = window {
                    z.set_scissor_rect(x, y, w, h);
                }
                z.set_bind_group(0, &self.common[pass], &[]);
                z.set_bind_group(1, &t.blank, &[]);
                if pass == 2 {
                    z.set_pipeline(&self.pipelines.room_depth);
                    self.horizon.draw_depth(&mut z, &frustum, dream_layer);
                } else {
                    if self.room.any_covered || self.foreground.any_covered {
                        if self.room.any_covered {
                            self.room.depth_prepass(
                                &mut z,
                                &self.meshes,
                                &frustum,
                                floor_opaque,
                                &self.pipelines.room_depth_solid,
                                &self.pipelines.room_depth,
                            );
                        }
                        if self.foreground.any_covered {
                            self.foreground.depth_prepass(
                                &mut z,
                                &self.meshes,
                                &frustum,
                                floor_opaque,
                                &self.pipelines.room_depth_solid,
                                &self.pipelines.room_depth,
                            );
                        }
                    }
                    if floor_only || pass == 1 {
                        z.set_pipeline(&self.pipelines.room_depth);
                        self.horizon.draw_depth(&mut z, &frustum, true);
                    }
                    if floor_only {
                        draw_cast(
                            &mut z,
                            &self.pipelines.skin_depth_clipped,
                            &self.pipelines.skin_depth,
                            false,
                            true,
                            true,
                        );
                    }
                }
            }
            if stage && !pre_cast_stage {
                stage_depth(&mut cmd, &mut times, t, view, &frustum, &ordered);
                if let Some(rays) = rays.as_mut().filter(|_| view.mood.z > 0.) {
                    rays.cast(
                        &mut cmd,
                        &mut times,
                        flags.impulse_color.w > 0.5,
                        view.jitter.z >= 1.0,
                    );
                }
            }
            // Split additive particle/glint overlays on stage so TAA settles
            // opaque/alpha geometry before additive overlays are drawn. On the
            // blurred floor reflection, micro-particles are skipped so no extra
            // pass split (tile store/load) is needed.
            let split_fx = stage;
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                timestamp_writes: times.render(match pass {
                    0 => "floor",
                    1 => "mirror",
                    2 => "waterline",
                    STAGE => "stage",
                    4 => "portal1",
                    5 => "portal2",
                    _ => "portal_deep",
                }),
                label: Some(match pass {
                    0 => "Polished stone",
                    1 => "Looking glass",
                    2 => "Waterline",
                    STAGE => "Stage",
                    _ => "Linked room",
                }),
                color_attachments: &[Some(gpu::RenderPassColorAttachment {
                    view: colour,
                    resolve_target: None,
                    depth_slice: None,
                    ops: gpu::Operations {
                        load: gpu::LoadOp::Clear(if pass == 0 {
                            gpu::Color::TRANSPARENT
                        } else {
                            gpu::Color::BLACK
                        }),
                        store: gpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: depth_view,
                    depth_ops: Some(gpu::Operations {
                        load: if has_prepass {
                            gpu::LoadOp::Load
                        } else {
                            gpu::LoadOp::Clear(1.)
                        },
                        store: if pass == 2
                            || (!stage
                                && standing == 0
                                && !split_fx
                                && !(pass == 0 && self.water.is_some()))
                        {
                            gpu::StoreOp::Discard
                        } else {
                            gpu::StoreOp::Store
                        },
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            if let Some([x, y, w, h]) = window {
                r.set_scissor_rect(x, y, w, h);
            }
            if pass == 2 {
                r.set_pipeline(horizon_pipeline);
                r.set_bind_group(0, &self.valley[pass], &[]);
                r.set_bind_group(1, glass, &[]);
                self.horizon
                    .draw(&mut r, &frustum, &self.pipelines, dream_layer);
                if !dream_layer {
                    self.horizon.life.draw_opaque(
                        &self.device,
                        &mut r,
                        &frustum,
                        &self.pipelines,
                        &self.valley[pass],
                    );
                }
                r.set_pipeline(&self.pipelines.sky);
                r.set_bind_group(0, &self.common[pass], &[]);
                r.draw(0..3, 0..1);
                if !dream_layer {
                    self.horizon.spray.draw(
                        &mut r,
                        &frustum,
                        &self.pipelines.spillway,
                        &self.valley[pass],
                    );
                    self.horizon.life.draw_fx(
                        &self.device,
                        &mut r,
                        &frustum,
                        &self.pipelines,
                        &self.valley[pass],
                    );
                }
                continue;
            }
            r.set_bind_group(0, &self.common[pass], &[]);
            r.set_bind_group(1, glass, &[]);
            let solid_pipes = solid_pipes(lit);
            let clipped_pipes: [&gpu::RenderPipeline; 6] = [
                &self.pipelines.opaque[lit],
                &self.pipelines.clipped[lit],
                if floor_only {
                    &self.pipelines.core_clipped_wall[lit]
                } else {
                    &self.pipelines.core_clipped[lit]
                },
                &self.pipelines.core_clipped_wall[lit],
                &self.pipelines.clipped[lit],
                &self.pipelines.core_clipped_wall[lit],
            ];
            for batch in [&self.room, &self.foreground] {
                batch.colour_opaque(
                    &mut r,
                    &self.meshes,
                    &frustum,
                    floor_opaque,
                    solid_pipes,
                    if has_prepass { solid_pipes } else { clipped_pipes },
                );
            }
            r.set_pipeline(horizon_pipeline);
            r.set_bind_group(0, &self.valley[pass], &[]);
            self.horizon
                .draw(&mut r, &frustum, &self.pipelines, pass < STAGE);
            if pass >= STAGE {
                self.horizon.life.draw_opaque(
                    &self.device,
                    &mut r,
                    &frustum,
                    &self.pipelines,
                    &self.valley[pass],
                );
            }
            r.set_bind_group(0, &self.common[pass], &[]);
            draw_cast(
                &mut r,
                if stage || floor_only {
                    &self.pipelines.skin_solid[lit]
                } else {
                    &self.pipelines.skin[lit]
                },
                &self.pipelines.skin[lit],
                false,
                pass < STAGE,
                pass < STAGE,
            );
            if pass >= STAGE {
                t.portals.draw(&mut r, pass, &self.pipelines, &t.blank);
            }
            // Shade sky only where depth remains at the cleared far plane (1.0).
            r.set_pipeline(&self.pipelines.sky);
            r.set_bind_group(0, &self.common[pass], &[]);
            r.draw(0..3, 0..1);
            if pass >= STAGE
                || (floor_only && self.horizon.sea.is_some_and(|y| y + 3.0 >= v.reflection_y))
            {
                self.horizon.spray.draw(
                    &mut r,
                    &frustum,
                    &self.pipelines.spillway,
                    &self.valley[pass],
                );
            }
            if pass >= STAGE {
                self.horizon.life.draw_fx(
                    &self.device,
                    &mut r,
                    &frustum,
                    &self.pipelines,
                    &self.valley[pass],
                );
            }
            r.set_bind_group(0, &self.common[pass], &[]);
            if pass >= STAGE {
                // Frayed edges blend over everything opaque behind them.
                draw_cast(
                    &mut r,
                    &self.pipelines.wisps[lit],
                    &self.pipelines.wisps[lit],
                    true,
                    false,
                    false,
                );
            }
            if veiled {
                let [lower, upper] = self.weft.1.clone();
                let back = palette[0][4].transform_vector3(Vec3::NEG_Z);
                let from = view.eye_time.truncate() - palette[0][4].w_axis.truncate();
                r.set_pipeline(&self.pipelines.tulle[lit]);
                r.set_bind_group(1, &self.cast[0].parts[0].material, &[]);
                r.set_index_buffer(self.weft.0.slice(..), gpu::IndexFormat::Uint16);
                let behind = back.dot(from) > 0.;
                for tier in if behind { [lower, upper] } else { [upper, lower] } {
                    r.draw_indexed(tier, 0, 0..1);
                }
            }
            r.set_bind_group(1, glass, &[]);
            let alpha_pipes: [&gpu::RenderPipeline; 12] = [
                &self.pipelines.alpha[lit],
                &self.pipelines.core_alpha[lit],
                &self.pipelines.optical_alpha[lit],
                &self.pipelines.shadow_decal,
                &self.pipelines.pane_alpha[lit],
                &self.pipelines.crystal_alpha,
                &self.pipelines.flame_alpha,
                &self.pipelines.scorch_alpha,
                &self.pipelines.fire_smoke_alpha,
                &self.pipelines.surface_fire_alpha,
                &self.pipelines.tableware_alpha[lit],
                &self.pipelines.water_alpha[lit],
            ];
            for batch in [&self.room, &self.foreground] {
                batch.colour_alpha(&mut r, &self.meshes, &frustum, floor_alpha, alpha_pipes);
            }
            let has_grains = pass >= STAGE && !v.dark && (unreal > 0. || v.flux.state[0] > 0.);
            let has_points = !v.points.is_empty();
            // A floor blurs them away, and they would cost as much there as in the room.
            let lights = light_shell
                .filter(|_| pass >= STAGE && (unreal > 0. || v.flux.state[0] > 0.))
                .and_then(|shell| self.lights[shell].as_ref());
            let has_motes = pass >= STAGE && standing > 0;
            let has_trails = stage && trail.past.is_some();
            if let Some(mut r) = if split_fx {
                drop(r);
                if stage {
                    t.settle_turn = 1 - t.settle_turn;
                    let mut c = cmd.begin_compute_pass(&gpu::ComputePassDescriptor {
                        label: Some("Temporal anti-aliasing"),
                        timestamp_writes: times.compute("settle"),
                    });
                    c.set_pipeline(&self.pipelines.settle);
                    c.set_bind_group(0, &t.settle[t.settle_turn], &[]);
                    c.dispatch_workgroups(t.w.div_ceil(8), t.h.div_ceil(8), 1);
                }
                if has_grains || has_points || has_motes || has_trails || lights.is_some() {
                    let mut dst = attachment(if stage { &t.hdr } else { colour }).unwrap();
                    dst.ops.load = gpu::LoadOp::Load;
                    let mut fx = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                        label: Some(if stage { "Stage fx" } else { "Floor fx" }),
                        timestamp_writes: times.render(if stage { "stage_fx" } else { "floor_fx" }),
                        color_attachments: &[Some(dst)],
                        depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                            view: if half { &t.reflection_depth } else { &t.depth },
                            depth_ops: Some(gpu::Operations {
                                load: gpu::LoadOp::Load,
                                store: if !stage && standing == 0 && self.water.is_none() {
                                    gpu::StoreOp::Discard
                                } else {
                                    gpu::StoreOp::Store
                                },
                            }),
                            stencil_ops: None,
                        }),
                        ..Default::default()
                    });
                    if let Some([x, y, w, h]) = window {
                        fx.set_scissor_rect(x, y, w, h);
                    }
                    fx.set_bind_group(0, &self.common[pass], &[]);
                    fx.set_bind_group(1, glass, &[]);
                    Some(fx)
                } else {
                    None
                }
            } else {
                Some(r)
            } {
                // No CPU copy of the current silhouette. The instance is the actor, and
                // every sample looks up that actor's current bone palette.
                // Skip micro-grain dust and static prism dust in the blurred floor reflection.
                if has_grains {
                    let detail = if !half {
                        1.
                    } else {
                        match self.reflections {
                            0 => 0.,
                            1 => 0.16,
                            _ => 0.32,
                        }
                    };
                    if detail > 0. {
                        r.set_pipeline(&self.pipelines.grains);
                        let observer = if pass > STAGE {
                            glam::vec2(view.eye_time.x, view.eye_time.z)
                        } else {
                            v.camera.p
                        };
                        for &id in &ordered {
                            // Nobody in the street wears sequins.
                            if met.iter().any(|p| p.slot == id) {
                                continue;
                            }
                            let gbounds = grain_posed[id];
                            if gbounds.is_none()
                                && pass > STAGE
                                && !t.portals.sees(pass, view, centers[id])
                            {
                                continue;
                            }
                            if !frustum.sees_grain(gbounds, view) {
                                continue;
                            }
                            let distance = if id < CAST {
                                v.cast[id].pos.distance(observer)
                            } else {
                                centers[id].distance(view.eye_time.truncate())
                            };
                            // coatGrain fades them out before this.
                            if distance > 13. {
                                continue;
                            }
                            let scale = (3.0 * v.zoom / distance.max(1.)).min(1.);
                            let filament = if flags.fabric[3] > 0. { 0.25 } else { 1. };
                            // Let the outline disappear with the actor's movement.
                            let life = if id < CAST {
                                (1. - v.cast[id].collapse * 1.65).clamp(0., 1.)
                            } else {
                                1.
                            };
                            let count =
                                (diffraction::N as f32 * life * filament * detail * scale * scale)
                                    as u32;
                            if count < 256 {
                                continue;
                            }
                            let actor = id as u32;
                            r.set_vertex_buffer(0, self.cast[model_id(id)].samples.slice(..));
                            r.draw(0..count * 3, actor..actor + 1);
                        }
                    }
                }
                if let Some((points, lights)) = lights {
                    r.set_pipeline(&self.pipelines.particles);
                    r.set_vertex_buffer(0, points.slice(..));
                    lights.visible(&frustum, |span| r.draw(6..9, span));
                }
                if has_points {
                    r.set_pipeline(&self.pipelines.particles);
                    r.set_vertex_buffer(0, self.sparks.slice(..));
                    r.draw(0..6, 0..v.points.len() as u32);
                }
                if has_motes {
                    r.set_pipeline(&self.pipelines.motes);
                    r.draw(0..6, 0..practicals::MOTES * standing);
                }
                if has_trails {
                    r.set_pipeline(&self.pipelines.trails);
                    r.set_bind_group(0, &t.afterimage, &[]);
                    r.draw(0..6, 0..t.samples);
                }
                drop(r);
            }
            // Beams also hang in front of a looking glass, portal and polished
            // floor. Expose them before reusing this pass's depth buffer.
            if standing > 0 && !stage {
                let mut dst = attachment(colour).unwrap();
                dst.ops.load = gpu::LoadOp::Load;
                let mut air = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                    label: Some("Light through the glass"),
                    timestamp_writes: times.render(match pass {
                        0 => "air_floor",
                        1 => "air_mirror",
                        4 => "air1",
                        5 => "air2",
                        _ => "air_deep",
                    }),
                    color_attachments: &[Some(dst)],
                    ..Default::default()
                });
                let [x, y, w, h] = window.unwrap();
                air.set_scissor_rect(x, y, w, h);
                haze(&mut air, &t.air[pass]);
            }
            if pass == 0
                && let Some(water) = &self.water
            {
                water.reflect(&mut cmd, view, colour, &t.reflection_depth, window, &mut times);
            }
            if pass == 0 && !t.floor_mips.is_empty() {
                for (mip_idx, (dst, bg)) in t.floor_mips.iter().enumerate() {
                    let mut mip = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                        label: Some("Floor reflection mip"),
                        timestamp_writes: times.render(match mip_idx {
                            0 => "floor_mip1",
                            1 => "floor_mip2",
                            2 => "floor_mip3",
                            _ => "floor_mip4",
                        }),
                        color_attachments: &[attachment(dst)],
                        ..Default::default()
                    });
                    mip.set_pipeline(&self.pipelines.downsample);
                    mip.set_bind_group(0, bg, &[]);
                    mip.draw(0..3, 0..1);
                }
            }
        }
        if let Some(water) = &mut self.water {
            water.draw(
                &mut cmd,
                &self.pipelines,
                &views[STAGE],
                (&t.hdr, &t.depth),
                &mut times,
            );
        }
        {
            let mut c = cmd.begin_compute_pass(&gpu::ComputePassDescriptor {
                label: Some("Light meter"),
                timestamp_writes: times.compute("meter"),
            });
            c.set_pipeline(&self.pipelines.meter);
            c.set_bind_group(0, &t.optical[0], &[]);
            c.set_bind_group(1, &t.meter_out, &[]);
            c.dispatch_workgroups(1, 1, 1);
        }
        for (idx, dest) in t.diffusion.iter().enumerate() {
            let air_attachments = [attachment(dest), attachment(&t.air_depth)];
            let one_attachment = [attachment(dest)];
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some(
                    [
                        "Emulsion",
                        "Halation",
                        "Light shafts & contact",
                        "Cross-screen filter",
                    ][idx],
                ),
                timestamp_writes: times.render(["emulsion", "halation", "shafts", "stars"][idx]),
                color_attachments: if idx == 2 {
                    &air_attachments
                } else {
                    &one_attachment
                },
                ..Default::default()
            });
            r.set_pipeline(&self.pipelines.optical[idx]);
            r.set_bind_group(0, &t.optical[idx % 2], &[]);
            r.draw(0..3, 0..1);
            if idx == 2 && standing > 0 {
                drop(r);
                let mut dst = attachment(dest).unwrap();
                dst.ops.load = gpu::LoadOp::Load;
                let mut hr = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                    label: Some("Standing beam haze"),
                    timestamp_writes: times.render("beam_haze"),
                    color_attachments: &[Some(dst)],
                    ..Default::default()
                });
                haze(&mut hr, &t.air[STAGE]);
            } else if idx == 3 && !v.dark && v.lens_focus <= 0. && stars > 0. {
                // Match starLens() in optics.wgsl. The diffraction pass already
                // binds both the quarter-size emulsion and the original HDR image.
                let source = t.diffusion[0].texture();
                r.set_pipeline(&self.pipelines.starburst);
                r.draw(0..3, 0..source.width().div_ceil(2) * source.height().div_ceil(2));
            }
        }
        for (label, name, pipe, bg, dst) in [
            (
                "Glow blur",
                "glow_blur",
                &self.pipelines.diffuse_glow,
                &t.optical[1],
                &t.glow_blur,
            ),
            (
                "Halo blur",
                "halo_blur",
                &self.pipelines.diffuse_halo,
                &t.optical_halo,
                &t.halo_blur,
            ),
        ] {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some(label),
                timestamp_writes: times.render(name),
                color_attachments: &[attachment(dst)],
                ..Default::default()
            });
            r.set_pipeline(pipe);
            r.set_bind_group(0, bg, &[]);
            r.draw(0..3, 0..1);
        }
        let post = if glass > 0. {
            if t.cinema.is_none() {
                let film = Negatives {
                    device: &self.device,
                    layout: &self.pipelines.film,
                    sampler: &t.clamp_linear,
                    exposure: &self.exposure,
                    frame: &self.frame[STAGE],
                    field: &self.lighting.fields[0],
                    depth: &t.depth,
                };
                t.cinema = Some(anamorphic::Glass::new(&film, t));
            }
            let cinema = t.cinema.as_ref().expect("just fitted");
            cinema.expose(&mut cmd, &self.pipelines.anamorphic, &mut times);
            &cinema.film
        } else {
            // A photograph only borrows the camera for a moment.
            if v.lens_focus <= 0. {
                t.cinema = None;
            }
            &t.post
        };
        if let Some((ref ultra_view, ref rcas_bg)) = t.ultra_film {
            {
                let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                    label: Some("Filmic finish (Ultra)"),
                    timestamp_writes: times.render("film"),
                    color_attachments: &[attachment(ultra_view)],
                    ..Default::default()
                });
                r.set_pipeline(&self.pipelines.post_hdr);
                r.set_bind_group(0, post, &[]);
                r.draw(0..3, 0..1);
            }
            {
                let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                    label: Some("Ultra RCAS finish"),
                    timestamp_writes: times.render("rcas"),
                    color_attachments: &[attachment(output)],
                    ..Default::default()
                });
                r.set_pipeline(&self.pipelines.ultra_rcas);
                r.set_bind_group(0, rcas_bg, &[]);
                r.draw(0..3, 0..1);
            }
        } else {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Filmic finish"),
                timestamp_writes: times.render("film"),
                color_attachments: &[attachment(output)],
                ..Default::default()
            });
            r.set_pipeline(&self.pipelines.post);
            r.set_bind_group(0, post, &[]);
            r.draw(0..3, 0..1);
        }
        if read {
            let capture = t
                .capture
                .as_ref()
                .expect("capture initialized for readback");
            cmd.copy_texture_to_buffer(
                capture.output.as_image_copy(),
                gpu::TexelCopyBufferInfo {
                    buffer: &capture.staging,
                    layout: gpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(capture.stride),
                        rows_per_image: Some(t.h),
                    },
                },
                capture.output.size(),
            );
        }
        self.submitted += 1;
        let done = self.submitted;
        let completed = Arc::clone(&self.completed);
        cmd.on_submitted_work_done(move || {
            completed.fetch_max(done, Ordering::Release);
        });
        times.finish(&mut cmd);
        q.submit([cmd.finish()]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    #[test]
    fn colours_split_further_in_deeper_dreams_and_when_the_room_is_rewritten() {
        let depth = [0., 1., 2., 3.].map(|depth| dispersion(depth, 0., 0.));
        assert_eq!(depth[0], 1.);
        assert!(depth.is_sorted_by(|a, b| a + 0.4 < *b), "{depth:?}");
        // A rewrite at the reception outdoes the deepest dream at rest.
        assert!(dispersion(0., 0.72, 0.) > depth[3]);
        assert!(dispersion(0., 0., 0.9) > 1.8);
        assert_eq!(dispersion(0., 0., 0.3), 1.);
    }

    #[test]
    fn compact_triangle_indices_keep_the_last_vertex_and_never_wrap() {
        let ids = [65_535, 0, 1, 1, 2, 65_535];
        let compact = compact_indices(65_536, &ids).unwrap();
        assert_eq!(compact.into_iter().map(u32::from).collect::<Vec<_>>(), ids);
        assert!(compact_indices(65_537, &[0, 1, 65_536]).is_none());
        assert!(compact_indices(3, &[0, 1, 65_536]).is_none());
    }

    fn test_room(scene: u32) -> RoomKey {
        RoomKey {
            scene,
            revision: u64::from(scene),
        }
    }

    #[test]
    fn a_full_descent_keeps_the_hotel_until_the_last_wake() {
        let mut cache = RoomCache::default();
        let mut room = Instances::scene();
        let mut meshes = BTreeMap::new();
        for id in 1..=4 {
            assert!(!cache.swap(test_room(id), u64::from(id), &mut room, &mut meshes));
            room.draws.push((Shape::Block, 0..id));
        }
        for id in [3, 2, 1, 2, 3, 4, 3, 2, 1] {
            assert!(cache.swap(test_room(id), u64::from(id), &mut room, &mut meshes));
            assert_eq!(room.draws, [(Shape::Block, 0..id)]);
            assert_eq!(cache.suspended.len(), MAX_CACHED_ROOMS);
        }
        // A moved fixture must not reuse stale instance transforms.
        assert!(!cache.swap(test_room(2), 5, &mut room, &mut meshes));
        assert!(room.draws.is_empty());
        assert!(cache.swap(test_room(1), 1, &mut room, &mut meshes));
        assert!(cache.swap(test_room(2), 5, &mut room, &mut meshes));
        assert!(room.draws.is_empty());
        assert!(!cache.swap(test_room(6), 6, &mut room, &mut meshes));
        assert_eq!(cache.suspended.len(), MAX_CACHED_ROOMS);
    }

    #[test]
    fn edits_and_undo_inside_the_third_dream_preserve_the_whole_path_home() {
        let mut cache = RoomCache::default();
        let mut room = Instances::scene();
        let mut meshes = BTreeMap::new();
        for id in 1..=4 {
            assert!(!cache.swap(test_room(id), u64::from(id), &mut room, &mut meshes));
            room.draws.push((Shape::Block, 0..id));
        }
        for revision in 5..=12 {
            let edited = RoomKey { scene: 4, revision };
            assert!(!cache.swap(edited, revision, &mut room, &mut meshes));
            // A normal upload clears the draws and reuses the same storage.
            room.draws.clear();
            room.draws.push((Shape::Block, 0..revision as u32));
            assert_eq!(cache.suspended.len(), 3);
        }
        for id in [3, 2, 1] {
            assert!(cache.swap(test_room(id), u64::from(id), &mut room, &mut meshes));
            assert_eq!(room.draws, [(Shape::Block, 0..id)]);
        }
        // Re-entering a re-created scene must retire its previous layout.
        assert!(!cache.swap(test_room(4), 4, &mut room, &mut meshes));
        assert!(room.draws.is_empty());
    }

    fn sync_movers(
        cache: &mut BTreeMap<Shape, ()>,
        foreground: &Batch,
        lens_focus: f32,
    ) -> (usize, usize) {
        let before = cache.len();
        retain_movers(cache, foreground, lens_focus);
        let evicted = before - cache.len();
        let mut inserted = 0;
        for &key in foreground.opaque.keys().chain(foreground.alpha.keys()) {
            let ck = mesh_key(key);
            if matches!(ck, Shape::Moving(..)) && cache.insert(ck, ()).is_none() {
                inserted += 1;
            }
        }
        (evicted, inserted)
    }

    #[test]
    fn brass_ejection_and_photographs_do_not_churn_moving_mesh_cache() {
        let mut g = Game::new(613998).unwrap();
        g.start();
        g.rule(include_str!("../studies/medusa.js"), 0).unwrap();
        g.rule(include_str!("../studies/nautilus.js"), 0).unwrap();
        g.rule(
            r#"wield('Tin reed',[box("metal",[0,0,0],[.07,.09,.6])],firearm({rate:8}),{length:.7})"#,
            0,
        )
        .unwrap();

        let foreground = |game: &Game, with_hand: bool| {
            let mut v = game.view();
            if with_hand && let Some((held, stride, pace)) = v.hand {
                held.draw(&mut v.foreground, Mat4::IDENTITY, v.time, stride, pace);
            }
            v.foreground
        };

        let mut cache = BTreeMap::new();
        let fg0 = foreground(&g, true);
        let raw_keys = fg0
            .opaque
            .keys()
            .chain(fg0.alpha.keys())
            .filter(|k| matches!(k, Shape::Moving(..)))
            .count();
        let (ev0, ins0) = sync_movers(&mut cache, &fg0, 0.);
        assert_eq!(ev0, 0);
        // Repeated handheld parts (sleeves, runner, carrier) share one entry per id.
        assert!(
            ins0 < raw_keys,
            "expected deduplication: {ins0} < {raw_keys}"
        );

        // Ejecting brass shifts every subsequent Batch::authored slot, but must
        // insert only the brass casing and evict zero existing moving meshes.
        g.press_trigger();
        g.release_trigger();
        for _ in 0..4 {
            g.tick();
        }
        let fg1 = foreground(&g, true);
        let (ev1, ins1) = sync_movers(&mut cache, &fg1, 0.);
        assert_eq!((ev1, ins1), (0, 1));

        // An offscreen photograph frame omits the held tool (hand: None) with
        // lens_focus > 0; cached handheld meshes must stay resident.
        let fg_photo = foreground(&g, false);
        let (ev_photo, ins_photo) = sync_movers(&mut cache, &fg_photo, 3.5);
        assert_eq!((ev_photo, ins_photo), (0, 0));

        // Retiring a motion evicts its meshes on the next normal frame.
        g.rule("eraseMotion(w.environment.motion[0].name)", 0)
            .unwrap();
        let fg_after = foreground(&g, true);
        let (ev_after, ins_after) = sync_movers(&mut cache, &fg_after, 0.);
        assert!(ev_after > 0);
        assert_eq!(ins_after, 0);
    }

    #[test]
    fn hidden_zero_instances_are_filtered_out_of_gpu_batches() {
        use glam::Vec3Swizzles;
        let mut g = Game::new(613998).unwrap();
        g.start();
        let form = dream_scenery::form("table", 2).unwrap();
        let tc = glam::vec3(6.55, form.height, -4.85);
        let glass = dream_scenery::table_items(2)
            .into_iter()
            .find(|it| matches!(it.part, dream_scenery::TablePart::Glass(true)))
            .unwrap();
        let gw = glam::vec3(6.55, 0., -4.85) + glass.at;
        let dir = (gw - tc).xz().normalize();
        let start = gw.xz() - dir * 0.22;
        let rule = format!(
            "const p=craft('Puck',{:.4},{:.4},[box('brass',[0,0.03,0],[0.14,0.06,0.14])]);
             styleProp('Puck',{:.4},{:.4},{{lift:{:.4}}});
             loose(p,{{mass:0.7,friction:0.04,velocity:[{:.4},0,{:.4}]}});",
            start.x,
            start.y,
            start.x,
            start.y,
            form.height + 0.002,
            dir.x * 3.0,
            dir.y * 3.0
        );
        g.rule(&rule, 0).unwrap();
        for _ in 0..12 {
            g.tick();
        }
        let table_key = Shape::Recipe("table", 2, 1_f32.to_bits(), false);
        let rows = &g.hotel.room.opaque[&table_key];
        assert!(rows.iter().any(|i| i.transform == Mat4::ZERO));
        assert!(
            rows.iter().filter(|i| live_instance(i)).count() == 0,
            "hidden intact table instance must be excluded from GPU upload and culling groups"
        );
    }

    #[test]
    fn one_by_one_ensure_reflection_allocates_once_and_does_not_leak_per_frame() {
        let instance = gpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&gpu::RequestAdapterOptions {
            power_preference: gpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .unwrap();
        let (d, _) = pollster::block_on(adapter.request_device(&gpu::DeviceDescriptor {
            label: Some("tiny_targets"),
            required_limits: gpu::Limits::default(),
            ..Default::default()
        }))
        .unwrap();
        let pipelines = Pipelines::new(
            &d,
            pipeline::StartupConfig {
                adapter: &adapter,
                output: pipeline::OUTPUT,
                reflections: 2,
                ultra: false,
                rt_enabled: false,
            },
        );
        let exposure = storage(&d, "Exposure", Use::UNIFORM, 64);
        let frames =
            std::array::from_fn(|_| storage(&d, "Camera", Use::UNIFORM, size_of::<Frame>() as u64));
        let fields = volume::Fields::new(&d);
        let field_view = fields.textures()[0].create_view(&Default::default());
        let mut targets = Targets::new(
            &d,
            &pipelines,
            (1, 1),
            (&exposure, &frames),
            &fields.textures()[0],
            2,
            false,
        );
        assert_eq!((targets.rw, targets.rh), (1, 1));
        assert!(targets.reflection[1] == targets.fallback);
        targets.ensure_reflection(&d, &pipelines, &frames, &field_view, 1);
        let first = targets.reflection[1].clone();
        assert!(first != targets.fallback);
        // Previously checked width() == 1, which stayed true at rw == 1 and rebuilt every frame.
        targets.ensure_reflection(&d, &pipelines, &frames, &field_view, 1);
        assert!(targets.reflection[1] == first);
        // Changing reflection tier refreshes reflection_depth and air[0..STAGE] cleanly.
        targets.set_reflections(&d, &pipelines, &frames, &field_view, 1);
        assert_eq!((targets.rw, targets.rh), (1, 1));
    }

    #[test]
    fn hidden_mirror_produces_no_reflection_plane() {
        let mut batch = Batch::default();
        batch.put(
            Shape::Recipe("mirror", 0, 1_f32.to_bits(), false),
            Mat4::ZERO,
            geometry::WHITE,
        );
        let plane = looking_glass(&batch, glam::vec3(0., 1.6, 5.), Mat4::IDENTITY, None);
        assert!(plane.is_none(), "expected no plane, got {plane:?}");
    }
}
