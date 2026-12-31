use crate::{
    geometry::{Instance, Vertex},
    stage::LightPoint,
    wardrobe::SkinVertex,
};
use wgpu::*;
pub const HDR: TextureFormat = TextureFormat::Rgba16Float;
pub const DEPTH: TextureFormat = TextureFormat::Depth32Float;
pub const STRIDE: TextureFormat = TextureFormat::Rgba16Float;
pub const VALLEY_DEPTH: TextureFormat = TextureFormat::Depth16Unorm;
pub const OUTPUT: TextureFormat = TextureFormat::Bgra8UnormSrgb;

pub fn hdr_rgb(d: &Device) -> TextureFormat {
    if d.features().contains(Features::RG11B10UFLOAT_RENDERABLE) {
        TextureFormat::Rg11b10Ufloat
    } else {
        HDR
    }
}

// Blend straight-alpha RGB while preserving destination alpha (face holdout
// on the stage and reflected inverse depth on the floor reflection pass).
const ALPHA_KEEP: BlendState = BlendState {
    color: BlendState::ALPHA_BLENDING.color,
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

pub struct Pipelines {
    pub occlusion: BindGroupLayout,
    pub projection: BindGroupLayout,
    pub cast_shadow: RenderPipeline,
    pub object_shadow: RenderPipeline,
    pub valley_shadow: RenderPipeline,
    pub common: BindGroupLayout,
    pub cloth: BindGroupLayout,
    pub glass: BindGroupLayout,
    pub film: BindGroupLayout,
    pub opaque: [RenderPipeline; 2],
    pub landscape: RenderPipeline,
    pub open_landscape: RenderPipeline,
    pub town_front: [RenderPipeline; 2],
    pub town_trim: [RenderPipeline; 2],
    pub town_pierced: RenderPipeline,
    pub quay: [RenderPipeline; 2],
    pub covered: [RenderPipeline; 2],
    pub core_covered: [RenderPipeline; 2],
    pub core_wall: [RenderPipeline; 2],
    pub room_depth: RenderPipeline,
    pub room_depth_solid: RenderPipeline,
    pub skin_depth: RenderPipeline,
    pub skin_stride: RenderPipeline,
    pub gloss: RenderPipeline,
    pub temporal: BindGroupLayout,
    pub settle: RenderPipeline,
    pub clipped: [RenderPipeline; 2],
    pub core_clipped: [RenderPipeline; 2],
    pub core_clipped_wall: [RenderPipeline; 2],
    pub threshold: RenderPipeline,
    pub skin: [RenderPipeline; 2],
    pub wisps: [RenderPipeline; 2],
    pub tulle: [RenderPipeline; 2],
    pub alpha: [RenderPipeline; 2],
    pub core_alpha: [RenderPipeline; 2],
    pub optical_alpha: [RenderPipeline; 2],
    pub spillway: RenderPipeline,
    pub town_paths: BindGroupLayout,
    pub town_life: RenderPipeline,
    pub town_life_fx: RenderPipeline,
    pub town_life_glow: RenderPipeline,
    pub sky: RenderPipeline,
    pub particles: RenderPipeline,
    pub grains: RenderPipeline,
    pub optical: [RenderPipeline; 4],
    pub diffuse_glow: RenderPipeline,
    pub diffuse_halo: RenderPipeline,
    pub mip: BindGroupLayout,
    pub downsample: RenderPipeline,
    pub starburst: RenderPipeline,
    pub meter_out: BindGroupLayout,
    pub meter: ComputePipeline,
    pub linked_air: RenderPipeline,
    pub air: BindGroupLayout,
    pub shade: BindGroupLayout,
    pub beam_haze: RenderPipeline,
    pub motes: RenderPipeline,
    pub remember: BindGroupLayout,
    pub imprint: RenderPipeline,
    pub trails: RenderPipeline,
    pub post: RenderPipeline,
    pub post_hdr: RenderPipeline,
    pub ultra_rcas: RenderPipeline,
}
pub fn layout(d: &Device, name: &str, bindings: &[(ShaderStages, BindingType)]) -> BindGroupLayout {
    layout_from(d, name, bindings, 0)
}
fn layout_from(
    d: &Device,
    name: &str,
    bindings: &[(ShaderStages, BindingType)],
    start: u32,
) -> BindGroupLayout {
    let entries = bindings
        .iter()
        .enumerate()
        .map(|(i, (s, t))| BindGroupLayoutEntry {
            binding: start + i as u32,
            visibility: *s,
            ty: *t,
            count: None,
        })
        .collect::<Vec<_>>();
    d.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some(name),
        entries: &entries,
    })
}
fn layout_indexed(
    d: &Device,
    name: &str,
    bindings: &[(u32, (ShaderStages, BindingType))],
) -> BindGroupLayout {
    let entries = bindings
        .iter()
        .map(|&(binding, (visibility, ty))| BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        })
        .collect::<Vec<_>>();
    d.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some(name),
        entries: &entries,
    })
}
pub fn group(d: &Device, l: &BindGroupLayout, items: &[BindingResource]) -> BindGroup {
    group_from(d, l, items, 0)
}
pub fn group_indexed(
    d: &Device,
    l: &BindGroupLayout,
    items: &[(u32, BindingResource)],
) -> BindGroup {
    let entries = items
        .iter()
        .map(|(binding, r)| BindGroupEntry {
            binding: *binding,
            resource: r.clone(),
        })
        .collect::<Vec<_>>();
    d.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: l,
        entries: &entries,
    })
}
pub fn group_from(
    d: &Device,
    l: &BindGroupLayout,
    items: &[BindingResource],
    start: u32,
) -> BindGroup {
    let entries = items
        .iter()
        .enumerate()
        .map(|(i, r)| BindGroupEntry {
            binding: start + i as u32,
            resource: r.clone(),
        })
        .collect::<Vec<_>>();
    d.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: l,
        entries: &entries,
    })
}

impl Pipelines {
    pub fn new(d: &Device, output: TextureFormat) -> Self {
        let sampled = (
            ShaderStages::FRAGMENT,
            BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: true },
                view_dimension: TextureViewDimension::D2,
                multisampled: false,
            },
        );
        let sampler = (
            ShaderStages::FRAGMENT,
            BindingType::Sampler(SamplerBindingType::Filtering),
        );
        let uniform = (
            ShaderStages::VERTEX_FRAGMENT,
            BindingType::Buffer {
                ty: BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        );
        let storage = (
            ShaderStages::VERTEX,
            BindingType::Buffer {
                ty: BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
        );
        let depth = (
            ShaderStages::FRAGMENT,
            BindingType::Texture {
                sample_type: TextureSampleType::Depth,
                view_dimension: TextureViewDimension::D2,
                multisampled: false,
            },
        );
        let volume = (
            ShaderStages::FRAGMENT,
            BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: true },
                view_dimension: TextureViewDimension::D3,
                multisampled: false,
            },
        );
        let comparison = (
            ShaderStages::FRAGMENT,
            BindingType::Sampler(SamplerBindingType::Comparison),
        );
        let occlusion = layout(d, "Silhouette", &[uniform, storage]);
        let projection = layout_from(d, "Shadow camera", &[uniform], 7);
        let town_paths = layout_from(
            d,
            "Town paths",
            &[(ShaderStages::VERTEX_FRAGMENT, storage.1)],
            8,
        );
        let sampled_array = (
            ShaderStages::FRAGMENT,
            BindingType::Texture {
                sample_type: TextureSampleType::Float { filterable: true },
                view_dimension: TextureViewDimension::D2Array,
                multisampled: false,
            },
        );
        // Bindings 3 and 4 pack (marble, loom) and (cleft, scratches) into 2-layer
        // arrays so `[common, glass]` stays within the default 16 fragment textures.
        // Bindings 7..=20 keep their numbers so downstream shaders need not shift.
        let common = layout_indexed(
            d,
            "Stage",
            &[
                (0, uniform),
                (1, storage),
                (2, sampler),
                (3, sampled_array),
                (4, sampled_array),
                (7, sampled),
                (8, sampled),
                (9, sampled),
                (10, depth),
                (11, comparison),
                (12, sampled_array),
                (13, sampled),
                (14, volume),
                (15, volume),
                (16, sampled),
                (17, (ShaderStages::FRAGMENT, storage.1)),
                (18, uniform),
                (
                    19,
                    (
                        ShaderStages::FRAGMENT,
                        BindingType::Texture {
                            sample_type: TextureSampleType::Float { filterable: false },
                            view_dimension: TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                    ),
                ),
                (20, sampled),
            ],
        );
        let cloth = layout(d, "Wardrobe", &[sampled, sampled, uniform]);
        let glass = layout_from(
            d,
            "Planar surfaces",
            &[sampled, sampled, sampler, sampled],
            3,
        );
        // The starburst vertex stage reads both the reduced light and its HDR source;
        // the compute light meter reads hdr (binding 0), camera (binding 3) and depth (binding 5).
        let light = (ShaderStages::VERTEX_FRAGMENT, sampled.1);
        let meter_hdr = (ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE, sampled.1);
        let meter_cam = (ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE, uniform.1);
        let film_depth = (ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE, depth.1);
        let film = layout(
            d,
            "Negative",
            &[
                meter_hdr, sampler, uniform, meter_cam, volume, film_depth, light, sampled,
                sampled, sampled, sampled, sampled, sampled,
            ],
        );
        let meter_out = layout_from(
            d,
            "Light meter output",
            &[
                (
                    ShaderStages::COMPUTE,
                    BindingType::Buffer {
                        ty: BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                (
                    ShaderStages::COMPUTE,
                    BindingType::StorageTexture {
                        access: StorageTextureAccess::WriteOnly,
                        format: HDR,
                        view_dimension: TextureViewDimension::D2,
                    },
                ),
            ],
            2,
        );
        let mip = layout(d, "Mip downsample", &[sampled, sampler]);
        // The film's camera, field and depth keep their binding numbers, so
        // any view can lend its own depth without a whole film group.
        let air = layout_from(d, "View through haze", &[uniform, volume, depth], 3);
        let shade = layout(d, "Beam shadows", &[depth, comparison]);
        let scope = d.push_error_scope(ErrorFilter::Validation);
        // Specialize the lit fragment shaders so ordinary rooms and the
        // distant valley keep their original register pressure. The valley
        // also binds a different depth texture in the same slot.
        let world = |lamps: bool, core: bool| {
            let source = format!(
                "const MADE_LIGHTS:bool={lamps};\nconst CORE_ONLY:bool={core};\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
                dream_scenery::vista::FOLD,
                dream_scenery::MATERIALS,
                dream_scenery::vista::FINISH,
                dream_scenery::FIRE,
                concat!(include_str!("sky.wgsl"), "\n", include_str!("light.wgsl")),
                include_str!("thoroughfare.wgsl"),
                concat!(
                    include_str!("frame.wgsl"),
                    "\n",
                    include_str!("harmonics.wgsl"),
                    "\n",
                    include_str!("practicals.wgsl"),
                    "\n",
                    include_str!("flora.wgsl"),
                    "\n",
                    include_str!("glass.wgsl"),
                    "\n",
                    include_str!("fountain.wgsl"),
                    "\n",
                    include_str!("hotel.wgsl"),
                    "\n",
                    include_str!("stonework.wgsl"),
                    "\n",
                    include_str!("joinery.wgsl"),
                    "\n",
                    include_str!("canvases.wgsl"),
                    "\n",
                    include_str!("people.wgsl"),
                    "\n",
                    include_str!("tulle.wgsl"),
                    "\n",
                    include_str!("rime.wgsl"),
                    "\n",
                    include_str!("singe.wgsl"),
                    "\n",
                    include_str!("plume.wgsl"),
                    "\n",
                    include_str!("garment.wgsl"),
                    "\n",
                    include_str!("estuary.wgsl"),
                    "\n",
                    include_str!("../hyperhotel/palais.wgsl"),
                    "\n",
                    include_str!("mobius.wgsl"),
                    "\n",
                    include_str!("waterloop.wgsl"),
                    "\n",
                    include_str!("portals.wgsl"),
                    "\n",
                    include_str!("spillway.wgsl"),
                    "\n",
                    include_str!("townlife.wgsl"),
                    "\n",
                    include_str!("weather.wgsl"),
                    "\n",
                    include_str!("coachwork.wgsl")
                )
            );
            ShaderModuleDescriptor {
                label: Some(if core {
                    "The Grand Hotel (core)"
                } else {
                    "The Grand Hotel"
                }),
                source: ShaderSource::Wgsl(source.into()),
            }
        };
        let ((shader, with_lamps), (core_shader, core_with_lamps)) = rayon::join(
            || {
                rayon::join(
                    || d.create_shader_module(world(false, false)),
                    || d.create_shader_module(world(true, false)),
                )
            },
            || {
                rayon::join(
                    || d.create_shader_module(world(false, true)),
                    || d.create_shader_module(world(true, true)),
                )
            },
        );
        let grading = d.create_shader_module(ShaderModuleDescriptor {
            label: Some("Optics and memory"),
            source: ShaderSource::Wgsl(
                concat!(
                    include_str!("frame.wgsl"),
                    "\n",
                    include_str!("film.wgsl"),
                    "\n",
                    include_str!("optics.wgsl"),
                    "\n",
                    include_str!("flux.wgsl"),
                    "\n",
                    include_str!("haze.wgsl")
                )
                .into(),
            ),
        });
        let resolve = d.create_shader_module(ShaderModuleDescriptor {
            label: Some("Temporal anti-aliasing"),
            source: ShaderSource::Wgsl(
                concat!(
                    include_str!("frame.wgsl"),
                    "\n",
                    include_str!("temporal.wgsl")
                )
                .into(),
            ),
        });
        if let Some(e) = pollster::block_on(scope.pop()) {
            for module in [
                &resolve,
                &shader,
                &with_lamps,
                &core_shader,
                &core_with_lamps,
                &grading,
            ] {
                for m in pollster::block_on(module.get_compilation_info()).messages {
                    eprintln!("{}", m.message);
                }
            }
            panic!("Cannot compile the rendering pipeline: {e}");
        }
        let build = |vs: &str,
                     fs: &str,
                     bindings: &[Option<&BindGroupLayout>],
                     buffers: &[Option<VertexBufferLayout>],
                     blend: Option<BlendState>,
                     writes: bool,
                     lamps: bool,
                     core: bool| {
            let finish = matches!(fs, "film" | "ultra_rcas");
            let fullscreen = matches!(
                fs,
                "film"
                    | "film_ultra"
                    | "ultra_rcas"
                    | "soft"
                    | "wide"
                    | "diffuse_glow"
                    | "diffuse_halo"
                    | "downsample"
                    | "air"
                    | "linked_air"
                    | "beam_haze"
                    | "imprint"
                    | "diffraction"
                    | "starPixel"
                    | "settle"
            );
            let module = if fs == "settle" {
                &resolve
            } else if fullscreen || vs == "ghost" {
                &grading
            } else if core {
                &core_shader
            } else {
                &shader
            };
            let frag_module = if fs == "settle" {
                &resolve
            } else if fullscreen || vs == "ghost" {
                &grading
            } else if core {
                if lamps {
                    &core_with_lamps
                } else {
                    &core_shader
                }
            } else if lamps {
                &with_lamps
            } else {
                &shader
            };
            let layout = d.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some(fs),
                bind_group_layouts: bindings,
                immediate_size: 0,
            });
            let color_target = [Some(ColorTargetState {
                format: if finish {
                    output
                } else if matches!(fs, "clothStride" | "roomGloss") {
                    STRIDE
                } else if matches!(
                    fs,
                    "wide" | "diffuse_glow" | "diffuse_halo" | "diffraction" | "starPixel"
                ) {
                    hdr_rgb(d)
                } else {
                    HDR
                },
                blend,
                write_mask: ColorWrites::ALL,
            })];
            let air_targets = [
                Some(ColorTargetState {
                    format: HDR,
                    blend,
                    write_mask: ColorWrites::ALL,
                }),
                Some(ColorTargetState {
                    format: TextureFormat::R16Float,
                    blend: None,
                    write_mask: ColorWrites::RED,
                }),
            ];
            let prepassed = matches!(
                fs,
                "coveredPixel" | "clippedPixel" | "coreWallPixel" | "coreClippedPixel"
            );
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&layout),
                vertex: VertexState {
                    module,
                    entry_point: Some(vs),
                    buffers,
                    compilation_options: Default::default(),
                },
                primitive: PrimitiveState::default(),
                depth_stencil: (!fullscreen).then_some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(writes && !prepassed),
                    depth_compare: Some(if fs == "sky" || prepassed {
                        CompareFunction::Equal
                    } else {
                        CompareFunction::LessEqual
                    }),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: MultisampleState::default(),
                fragment: Some(FragmentState {
                    module: frag_module,
                    entry_point: Some(fs),
                    targets: if matches!(fs, "roomDepth" | "clothDepth") {
                        &[]
                    } else if fs == "air" {
                        &air_targets
                    } else {
                        &color_target
                    },
                    compilation_options: Default::default(),
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let new =
            |vs,
             fs,
             bindings: &[Option<&BindGroupLayout>],
             buffers: &[Option<VertexBufferLayout>],
             blend,
             writes| { build(vs, fs, bindings, buffers, blend, writes, false, false) };
        let lit_mode = |vs,
                        fs,
                        bindings: &[Option<&BindGroupLayout>],
                        buffers: &[Option<VertexBufferLayout>],
                        blend,
                        writes,
                        core| {
            let variant = |lamps| build(vs, fs, bindings, buffers, blend, writes, lamps, core);
            let (off, on) = rayon::join(|| variant(false), || variant(true));
            [off, on]
        };
        let lit =
            |vs,
             fs,
             bindings: &[Option<&BindGroupLayout>],
             buffers: &[Option<VertexBufferLayout>],
             blend,
             writes| { lit_mode(vs, fs, bindings, buffers, blend, writes, false) };
        let lit_core =
            |vs,
             fs,
             bindings: &[Option<&BindGroupLayout>],
             buffers: &[Option<VertexBufferLayout>],
             blend,
             writes| { lit_mode(vs, fs, bindings, buffers, blend, writes, true) };
        let buildings = [
            Some(VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2,3=>Float32x4,4=>Float32x4],
            }),
            Some(VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: VertexStepMode::Instance,
                attributes: &vertex_attr_array![5=>Float32x4,6=>Float32x4,7=>Float32x4,8=>Float32x4,9=>Float32x4,10=>Float32x4,11=>Float32x4],
            }),
        ];
        let actors = [Some(VertexBufferLayout {
            array_stride: size_of::<SkinVertex>() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2,3=>Float32x4,4=>Uint8x4,5=>Snorm8x4],
        })];
        let sparks = [Some(VertexBufferLayout {
            array_stride: size_of::<LightPoint>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![0=>Float32x4,1=>Float32x4],
        })];
        let add = BlendComponent {
            src_factor: BlendFactor::One,
            dst_factor: BlendFactor::One,
            operation: BlendOperation::Add,
        };
        let walls = [Some(&common), Some(&glass)];
        let wardrobe = [Some(&common), Some(&cloth)];
        // Metal can compile the expensive fragment variants concurrently.
        // These closures share only immutable layouts and shader modules.
        let room = |fs| lit("building", fs, &walls, &buildings, None, true);
        let core_room = |fs| lit_core("building", fs, &walls, &buildings, None, true);
        let rooms = || {
            rayon::join(
                || {
                    rayon::join(
                        || room("opaquePixel"),
                        || rayon::join(|| room("coveredPixel"), || room("clippedPixel")),
                    )
                },
                || {
                    rayon::join(
                        || rayon::join(|| core_room("coveredPixel"), || core_room("coreWallPixel")),
                        || {
                            rayon::join(
                                || core_room("clippedPixel"),
                                || core_room("coreClippedPixel"),
                            )
                        },
                    )
                },
            )
        };
        let alpha_pipeline = |fs| lit("building", fs, &walls, &buildings, Some(ALPHA_KEEP), false);
        let translucent = || {
            rayon::join(
                || alpha_pipeline("roomPixel"),
                || {
                    rayon::join(
                        || {
                            lit_core(
                                "building",
                                "coreAlphaPixel",
                                &walls,
                                &buildings,
                                Some(ALPHA_KEEP),
                                false,
                            )
                        },
                        || alpha_pipeline("opticalPixel"),
                    )
                },
            )
        };
        let landscape = || {
            use rayon::prelude::*;
            let outdoor: Vec<_> = [
                "horizonPixel",
                "openHorizonPixel",
                "frontPixel",
                "frontClipped",
                "trimPixel",
                "trimClipped",
                "piercedPixel",
                "quayPixel",
                "quayClipped",
            ]
            .into_par_iter()
            .map(|fs| new("building", fs, &walls, &buildings, None, true))
            .collect();
            <[RenderPipeline; 9]>::try_from(outdoor).unwrap()
        };
        let costumes = || {
            rayon::join(
                || lit_core("person", "clothPixel", &wardrobe, &actors, None, true),
                || {
                    let sheer = Some(ALPHA_KEEP);
                    rayon::join(
                        || lit_core("person", "wispPixel", &wardrobe, &actors, sheer, false),
                        || lit_core("tulle", "tullePixel", &wardrobe, &[], sheer, false),
                    )
                },
            )
        };
        let (
            (
                (opaque, (covered, clipped)),
                ((core_covered, core_wall), (core_clipped, core_clipped_wall)),
            ),
            (
                (alpha, (core_alpha, optical_alpha)),
                (
                    (skin, (wisps, tulle)),
                    [
                        landscape,
                        open_landscape,
                        front,
                        front_cut,
                        trim,
                        trim_cut,
                        town_pierced,
                        quay,
                        quay_cut,
                    ],
                ),
            ),
        ) = rayon::join(rooms, || {
            rayon::join(translucent, || rayon::join(costumes, landscape))
        });
        let room_depth = new("building", "roomDepth", &walls, &buildings, None, true);
        let room_depth_solid = {
            let layout = d.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("roomDepthSolid"),
                bind_group_layouts: &walls,
                immediate_size: 0,
            });
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("roomDepthSolid"),
                layout: Some(&layout),
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some("building"),
                    buffers: &buildings,
                    compilation_options: Default::default(),
                },
                primitive: PrimitiveState::default(),
                depth_stencil: Some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: MultisampleState::default(),
                fragment: None,
                multiview_mask: None,
                cache: None,
            })
        };
        let threshold = new(
            "threshold",
            "linkedRoom",
            &[Some(&common), Some(&glass)],
            &[Some(VertexBufferLayout {
                array_stride: 28,
                step_mode: VertexStepMode::Vertex,
                attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x4],
            })],
            None,
            true,
        );
        let spillway = new(
            "spillVertex",
            "spillPixel",
            &[Some(&common)],
            &buildings,
            Some(ALPHA_KEEP),
            false,
        );
        let town_life = new(
            "townLifeVertex",
            "townLifePixel",
            &[Some(&common), Some(&town_paths)],
            &buildings,
            None,
            true,
        );
        let town_life_fx = new(
            "townFxVertex",
            "townFxPixel",
            &[Some(&common), Some(&town_paths)],
            &buildings,
            Some(ALPHA_KEEP),
            false,
        );
        let town_life_glow = new(
            "townFxVertex",
            "townFxPixel",
            &[Some(&common), Some(&town_paths)],
            &buildings,
            Some(BlendState {
                color: add,
                alpha: BlendComponent {
                    src_factor: BlendFactor::Zero,
                    dst_factor: BlendFactor::One,
                    operation: BlendOperation::Add,
                },
            }),
            false,
        );
        let skin_depth = new("person", "clothDepth", &wardrobe, &actors, None, true);
        let gloss = new("building", "roomGloss", &walls, &buildings, None, false);
        let skin_stride = new(
            "personStride",
            "clothStride",
            &wardrobe,
            &actors,
            None,
            false,
        );
        let temporal = layout(
            d,
            "Temporal history",
            &[uniform, sampled, sampled, depth, sampled, sampler],
        );
        let settle = new("screen", "settle", &[Some(&temporal)], &[], None, false);
        let additive = Some(BlendState {
            color: add,
            alpha: BlendComponent {
                src_factor: BlendFactor::Zero,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::Add,
            },
        });
        let particles = new(
            "sprites",
            "sparkPixel",
            &[Some(&common)],
            &sparks,
            additive,
            false,
        );
        let remember = layout(
            d,
            "Unravelling surfaces",
            &[(ShaderStages::VERTEX, sampled.1), sampler, uniform, uniform],
        );
        let imprint = new("screen", "imprint", &[Some(&film)], &[], None, false);
        let trails = new(
            "ghost",
            "ghostPixel",
            &[Some(&remember)],
            &[],
            additive,
            false,
        );
        let mut grains = actors.clone();
        grains[0].as_mut().unwrap().step_mode = VertexStepMode::Instance;
        let grains = new(
            "coatGrain",
            "grainPixel",
            &[Some(&common)],
            &grains,
            additive,
            false,
        );
        let sky = new("screen", "sky", &[Some(&common)], &[], None, false);
        let optical = ["soft", "wide", "air", "diffraction"]
            .map(|f| new("screen", f, &[Some(&film)], &[], None, false));
        let diffuse_glow = new("screen", "diffuse_glow", &[Some(&film)], &[], None, false);
        let diffuse_halo = new("screen", "diffuse_halo", &[Some(&film)], &[], None, false);
        let downsample = new("screen", "downsample", &[Some(&mip)], &[], None, false);
        let meter_layout = d.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("meter"),
            bind_group_layouts: &[Some(&film), Some(&meter_out)],
            immediate_size: 0,
        });
        let meter = d.create_compute_pipeline(&ComputePipelineDescriptor {
            label: Some("meter"),
            layout: Some(&meter_layout),
            module: &grading,
            entry_point: Some("meter"),
            compilation_options: Default::default(),
            cache: None,
        });
        let starburst = new("star", "starPixel", &[Some(&film)], &[], additive, false);
        let linked_air = new("screen", "linked_air", &[Some(&film)], &[], additive, false);
        let haze = [Some(&air), Some(&shade)];
        let beam_haze = new("screen", "beam_haze", &haze, &[], additive, false);
        let motes = new("mote", "motePixel", &[Some(&common)], &[], additive, false);
        let post = new("screen", "film", &[Some(&film)], &[], None, false);
        let post_hdr = new("screen", "film_ultra", &[Some(&film)], &[], None, false);
        let ultra_rcas = new("screen", "ultra_rcas", &[Some(&film)], &[], None, false);
        let silhouettes = |vs: &str,
                           buffers: &[Option<VertexBufferLayout>],
                           local: bool,
                           depth_format: TextureFormat| {
            let groups = [Some(&occlusion), Some(&projection)];
            let layout = d.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some(vs),
                bind_group_layouts: if local { &groups } else { &groups[..1] },
                immediate_size: 0,
            });
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(vs),
                layout: Some(&layout),
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    buffers,
                    compilation_options: Default::default(),
                },
                primitive: PrimitiveState::default(),
                depth_stencil: Some(DepthStencilState {
                    format: depth_format,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: DepthBiasState {
                        constant: 2,
                        slope_scale: 1.4,
                        clamp: 0.,
                    },
                }),
                multisample: MultisampleState::default(),
                fragment: None,
                multiview_mask: None,
                cache: None,
            })
        };
        let cast_shadow = silhouettes("castShadow", &actors, true, DEPTH);
        let object_shadow = silhouettes("objectShadow", &buildings, true, DEPTH);
        let valley_shadow = silhouettes("valleyShadow", &buildings, false, VALLEY_DEPTH);
        Self {
            common,
            glass,
            cloth,
            film,
            opaque,
            landscape,
            open_landscape,
            town_front: [front, front_cut],
            town_trim: [trim, trim_cut],
            town_pierced,
            quay: [quay, quay_cut],
            covered,
            core_covered,
            core_wall,
            room_depth,
            room_depth_solid,
            skin_depth,
            skin_stride,
            gloss,
            temporal,
            settle,
            clipped,
            core_clipped,
            core_clipped_wall,
            threshold,
            alpha,
            core_alpha,
            optical_alpha,
            spillway,
            town_paths,
            town_life,
            town_life_fx,
            town_life_glow,
            skin,
            wisps,
            tulle,
            sky,
            particles,
            grains,
            post,
            post_hdr,
            ultra_rcas,
            remember,
            imprint,
            trails,
            optical,
            diffuse_glow,
            diffuse_halo,
            mip,
            downsample,
            starburst,
            meter_out,
            meter,
            linked_air,
            air,
            shade,
            beam_haze,
            motes,
            occlusion,
            projection,
            cast_shadow,
            object_shadow,
            valley_shadow,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_keep_preserves_straight_rgb_and_destination_alpha() {
        assert_eq!(ALPHA_KEEP.color.src_factor, BlendFactor::SrcAlpha);
        assert_eq!(ALPHA_KEEP.color.dst_factor, BlendFactor::OneMinusSrcAlpha);
        assert_eq!(ALPHA_KEEP.color.operation, BlendOperation::Add);
        assert_eq!(ALPHA_KEEP.alpha.src_factor, BlendFactor::Zero);
        assert_eq!(ALPHA_KEEP.alpha.dst_factor, BlendFactor::One);
        assert_eq!(ALPHA_KEEP.alpha.operation, BlendOperation::Add);
    }
}
