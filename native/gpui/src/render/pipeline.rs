use super::wgsl_prune::{Library, Spec, Stage};
use crate::{
    geometry::{Instance, Vertex},
    stage::LightPoint,
    wardrobe::SkinVertex,
};
use rayon::prelude::*;
use std::{
    collections::HashMap,
    ops::Deref,
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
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

const ADD: BlendComponent = BlendComponent {
    src_factor: BlendFactor::One,
    dst_factor: BlendFactor::One,
    operation: BlendOperation::Add,
};

const ADDITIVE: BlendState = BlendState {
    color: ADD,
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

const OVER: BlendComponent = BlendComponent {
    src_factor: BlendFactor::SrcAlpha,
    dst_factor: BlendFactor::OneMinusSrcAlpha,
    operation: BlendOperation::Add,
};

const METER_BLEND: BlendState = BlendState {
    color: OVER,
    alpha: OVER,
};

/// Startup hints used to compile only the pipelines required for the first
/// rendered frame upfront while warming rare variants on a background thread.
pub struct StartupConfig<'a> {
    pub adapter: &'a Adapter,
    pub output: TextureFormat,
    pub reflections: u8,
    pub ultra: bool,
    pub rt_enabled: bool,
}

type BuilderFn = Box<dyn FnOnce() -> RenderPipeline + Send>;

struct DeferredState {
    slot: OnceLock<RenderPipeline>,
    build: Mutex<Option<BuilderFn>>,
    ready: Condvar,
}

impl DeferredState {
    fn ensure(&self) {
        if self.slot.get().is_some() {
            return;
        }
        let builder = {
            let mut guard = self.build.lock().unwrap();
            if self.slot.get().is_some() {
                return;
            }
            match guard.take() {
                Some(b) => Some(b),
                None => {
                    while self.slot.get().is_none() {
                        guard = self.ready.wait(guard).unwrap();
                    }
                    return;
                }
            }
        };
        if let Some(build) = builder {
            let pipe = build();
            let _ = self.slot.set(pipe);
            let _guard = self.build.lock().unwrap();
            self.ready.notify_all();
        }
    }
}

/// A render pipeline that may either be ready immediately or compiling on a
/// background warmup thread; dereferencing blocks only if a frame needs it
/// before warmup finishes.
pub struct ReadyPipeline(Arc<DeferredState>);

impl ReadyPipeline {
    fn ready(pipe: RenderPipeline) -> Self {
        let slot = OnceLock::new();
        let _ = slot.set(pipe);
        Self(Arc::new(DeferredState {
            slot,
            build: Mutex::new(None),
            ready: Condvar::new(),
        }))
    }

    fn deferred(build: impl FnOnce() -> RenderPipeline + Send + 'static) -> Self {
        Self(Arc::new(DeferredState {
            slot: OnceLock::new(),
            build: Mutex::new(Some(Box::new(build))),
            ready: Condvar::new(),
        }))
    }

    #[inline]
    pub fn get(&self) -> &RenderPipeline {
        if let Some(pipe) = self.0.slot.get() {
            return pipe;
        }
        self.0.ensure();
        self.0.slot.get().expect("pipeline initialized")
    }
}

impl Deref for ReadyPipeline {
    type Target = RenderPipeline;

    #[inline]
    fn deref(&self) -> &RenderPipeline {
        self.get()
    }
}

struct WarmupQueue {
    cancelled: Arc<AtomicBool>,
    jobs: Mutex<Option<Vec<Arc<DeferredState>>>>,
    cache: Option<Arc<DiskPipelineCache>>,
}

impl WarmupQueue {
    fn start(&self) {
        let Some(jobs) = self.jobs.lock().unwrap().take() else {
            return;
        };
        if jobs.is_empty() {
            return;
        }
        let cancelled = Arc::clone(&self.cancelled);
        let cache = self.cache.clone();
        let _ = std::thread::Builder::new()
            .name("pipeline-warmup".into())
            .spawn(move || {
                for state in jobs {
                    if cancelled.load(Ordering::Acquire) {
                        return;
                    }
                    state.ensure();
                }
                if !cancelled.load(Ordering::Acquire)
                    && let Some(cache) = cache
                {
                    cache.persist();
                }
            });
    }
}

impl Drop for WarmupQueue {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

struct DiskPipelineCache {
    cache: PipelineCache,
    path: PathBuf,
}

impl DiskPipelineCache {
    fn open(d: &Device, adapter: &Adapter, shader_fingerprint: u64) -> Option<Arc<Self>> {
        if !d.features().contains(Features::PIPELINE_CACHE) {
            return None;
        }
        let key = wgpu::util::pipeline_cache_key(&adapter.get_info())?;
        let dir = cache_dir()?.join("after-the-vows").join("pipelines");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("{key}-{shader_fingerprint:016x}.bin"));
        let initial = std::fs::read(&path).ok();
        // SAFETY: `path` is keyed by adapter UUID/driver/pipeline_cache_key and
        // WGSL fingerprint; `fallback: true` lets the driver reject incompatible data.
        let cache = unsafe {
            d.create_pipeline_cache(&PipelineCacheDescriptor {
                label: Some("Renderer pipeline cache"),
                data: initial.as_deref(),
                fallback: true,
            })
        };
        Some(Arc::new(Self { cache, path }))
    }

    fn persist(&self) {
        let Some(data) = self.cache.get_data() else {
            return;
        };
        if data.is_empty() {
            return;
        }
        let tmp = self.path.with_extension("tmp");
        if std::fs::write(&tmp, &data).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
    }
}

fn cache_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Caches"))
    }
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        std::env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
    }
}

fn fnv1a64(parts: &[&str]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for part in parts {
        for &b in part.as_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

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
    pub opaque: [ReadyPipeline; 2],
    pub landscape: ReadyPipeline,
    pub open_landscape: ReadyPipeline,
    pub town_front: [ReadyPipeline; 2],
    pub town_trim: [ReadyPipeline; 2],
    pub town_pierced: ReadyPipeline,
    pub covered: [ReadyPipeline; 2],
    pub core_covered: [ReadyPipeline; 2],
    pub core_wall: [ReadyPipeline; 2],
    pub room_depth: RenderPipeline,
    pub skin_depth: RenderPipeline,
    pub skin_stride: RenderPipeline,
    pub gloss: ReadyPipeline,
    pub temporal: BindGroupLayout,
    pub settle: RenderPipeline,
    pub clipped: [ReadyPipeline; 2],
    pub core_clipped: [ReadyPipeline; 2],
    pub core_clipped_wall: [ReadyPipeline; 2],
    pub threshold: ReadyPipeline,
    pub skin: [ReadyPipeline; 2],
    pub wisps: [ReadyPipeline; 2],
    pub alpha: [ReadyPipeline; 2],
    pub core_alpha: [ReadyPipeline; 2],
    pub optical_alpha: [ReadyPipeline; 2],
    pub spillway: ReadyPipeline,
    pub sky: RenderPipeline,
    pub particles: RenderPipeline,
    pub grains: ReadyPipeline,
    pub optical: [RenderPipeline; 4],
    pub diffuse_glow: RenderPipeline,
    pub diffuse_halo: RenderPipeline,
    pub mip: BindGroupLayout,
    pub downsample: RenderPipeline,
    pub starburst: ReadyPipeline,
    pub meter: RenderPipeline,
    pub linked_air: ReadyPipeline,
    pub air: BindGroupLayout,
    pub shade: BindGroupLayout,
    pub beam_haze: ReadyPipeline,
    pub motes: ReadyPipeline,
    pub remember: BindGroupLayout,
    pub imprint: ReadyPipeline,
    pub trails: ReadyPipeline,
    pub post: ReadyPipeline,
    pub post_hdr: ReadyPipeline,
    pub ultra_rcas: ReadyPipeline,
    warmup: WarmupQueue,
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

pub fn group(d: &Device, l: &BindGroupLayout, items: &[BindingResource]) -> BindGroup {
    group_from(d, l, items, 0)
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

fn world_source() -> String {
    format!(
        "{}\n{}\n{}\n{}\n{}\n{}\n{}",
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
            include_str!("spillway.wgsl")
        )
    )
}

const GRADING_SOURCE: &str = concat!(
    include_str!("frame.wgsl"),
    "\n",
    include_str!("film.wgsl"),
    "\n",
    include_str!("optics.wgsl"),
    "\n",
    include_str!("flux.wgsl"),
    "\n",
    include_str!("haze.wgsl")
);

const RESOLVE_SOURCE: &str = concat!(
    include_str!("frame.wgsl"),
    "\n",
    include_str!("temporal.wgsl")
);

#[derive(Clone, Copy)]
enum Family {
    World,
    Grading,
    Resolve,
}

#[derive(Clone, Copy)]
enum VertexKind {
    None,
    Buildings,
    Actors,
    Grains,
    Sparks,
    Threshold,
}

#[derive(Clone, Copy)]
enum BindingKind {
    Walls,
    Wardrobe,
    CommonOnly,
    Film,
    Mip,
    AirShade,
    Remember,
    Temporal,
}

#[derive(Clone, Copy)]
struct PipeSpec {
    family: Family,
    vs: &'static str,
    fs: &'static str,
    bindings: BindingKind,
    vertices: VertexKind,
    blend: Option<BlendState>,
    writes: bool,
    lamps: bool,
    core: bool,
}

struct SharedResources {
    device: Device,
    output: TextureFormat,
    hdr_rgb: TextureFormat,
    world: Library,
    grading: Library,
    resolve: Library,
    vs_cache: Mutex<HashMap<(u8, &'static str), Arc<ShaderModule>>>,
    cache: Option<Arc<DiskPipelineCache>>,
    common: BindGroupLayout,
    cloth: BindGroupLayout,
    glass: BindGroupLayout,
    film: BindGroupLayout,
    mip: BindGroupLayout,
    air: BindGroupLayout,
    shade: BindGroupLayout,
    remember: BindGroupLayout,
    temporal: BindGroupLayout,
}

impl SharedResources {
    fn library(&self, family: Family) -> &Library {
        match family {
            Family::World => &self.world,
            Family::Grading => &self.grading,
            Family::Resolve => &self.resolve,
        }
    }

    fn vertex_module(&self, family: Family, vs: &'static str) -> Arc<ShaderModule> {
        let key = (family as u8, vs);
        if let Some(m) = self.vs_cache.lock().unwrap().get(&key).cloned() {
            return m;
        }
        let source = self.library(family).emit(&Spec {
            stage: Stage::Vertex,
            entry_point: vs,
            globals: &[],
            fn_bools: &[],
            fn_u32s: &[],
            prefix: "",
        });
        let module = Arc::new(self.device.create_shader_module(ShaderModuleDescriptor {
            label: Some(vs),
            source: ShaderSource::Wgsl(source.into()),
        }));
        let mut cache = self.vs_cache.lock().unwrap();
        Arc::clone(cache.entry(key).or_insert(module))
    }

    fn fragment_module(&self, spec: PipeSpec) -> ShaderModule {
        let source = match spec.family {
            Family::World => emit_world_fragment(&self.world, spec.fs, spec.lamps, spec.core),
            Family::Grading => self.grading.emit(&Spec {
                stage: Stage::Fragment,
                entry_point: spec.fs,
                globals: &[],
                fn_bools: &[],
                fn_u32s: &[],
                prefix: "",
            }),
            Family::Resolve => self.resolve.emit(&Spec {
                stage: Stage::Fragment,
                entry_point: spec.fs,
                globals: &[],
                fn_bools: &[],
                fn_u32s: &[],
                prefix: "",
            }),
        };
        self.device.create_shader_module(ShaderModuleDescriptor {
            label: Some(spec.fs),
            source: ShaderSource::Wgsl(source.into()),
        })
    }

    fn build(&self, spec: PipeSpec) -> RenderPipeline {
        let fullscreen = matches!(
            spec.fs,
            "film"
                | "film_ultra"
                | "ultra_rcas"
                | "soft"
                | "wide"
                | "meter"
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
        let finish = matches!(spec.fs, "film" | "ultra_rcas");
        let vs_mod = self.vertex_module(spec.family, spec.vs);
        let fs_mod = self.fragment_module(spec);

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
        let grains = [Some(VertexBufferLayout {
            array_stride: size_of::<SkinVertex>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2,3=>Float32x4,4=>Uint8x4,5=>Snorm8x4],
        })];
        let sparks = [Some(VertexBufferLayout {
            array_stride: size_of::<LightPoint>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![0=>Float32x4,1=>Float32x4],
        })];
        let threshold_buf = [Some(VertexBufferLayout {
            array_stride: 28,
            step_mode: VertexStepMode::Vertex,
            attributes: &vertex_attr_array![0=>Float32x3,1=>Float32x4],
        })];

        let buffers: &[Option<VertexBufferLayout>] = match spec.vertices {
            VertexKind::None => &[],
            VertexKind::Buildings => &buildings,
            VertexKind::Actors => &actors,
            VertexKind::Grains => &grains,
            VertexKind::Sparks => &sparks,
            VertexKind::Threshold => &threshold_buf,
        };

        let walls = [Some(&self.common), Some(&self.glass)];
        let wardrobe = [Some(&self.common), Some(&self.cloth)];
        let common_only = [Some(&self.common)];
        let film_bg = [Some(&self.film)];
        let mip_bg = [Some(&self.mip)];
        let air_shade = [Some(&self.air), Some(&self.shade)];
        let remember_bg = [Some(&self.remember)];
        let temporal_bg = [Some(&self.temporal)];

        let bindings: &[Option<&BindGroupLayout>] = match spec.bindings {
            BindingKind::Walls => &walls,
            BindingKind::Wardrobe => &wardrobe,
            BindingKind::CommonOnly => &common_only,
            BindingKind::Film => &film_bg,
            BindingKind::Mip => &mip_bg,
            BindingKind::AirShade => &air_shade,
            BindingKind::Remember => &remember_bg,
            BindingKind::Temporal => &temporal_bg,
        };

        let layout = self
            .device
            .create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some(spec.fs),
                bind_group_layouts: bindings,
                immediate_size: 0,
            });
        let color_target = [Some(ColorTargetState {
            format: if finish {
                self.output
            } else if matches!(spec.fs, "clothStride" | "roomGloss") {
                STRIDE
            } else if matches!(
                spec.fs,
                "wide" | "diffuse_glow" | "diffuse_halo" | "diffraction" | "starPixel"
            ) {
                self.hdr_rgb
            } else {
                HDR
            },
            blend: spec.blend,
            write_mask: ColorWrites::ALL,
        })];
        self.device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some(spec.fs),
            layout: Some(&layout),
            vertex: VertexState {
                module: &vs_mod,
                entry_point: Some(spec.vs),
                buffers,
                compilation_options: Default::default(),
            },
            primitive: PrimitiveState::default(),
            depth_stencil: (!fullscreen).then_some(DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(spec.writes),
                depth_compare: Some(if spec.fs == "sky" {
                    CompareFunction::Equal
                } else {
                    CompareFunction::LessEqual
                }),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module: &fs_mod,
                entry_point: Some(spec.fs),
                targets: if matches!(spec.fs, "roomDepth" | "clothDepth") {
                    &[]
                } else {
                    &color_target
                },
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: self.cache.as_ref().map(|c| &c.cache),
        })
    }
}

fn emit_world_fragment(lib: &Library, fs: &str, lamps: bool, core: bool) -> String {
    let prefix = format!("const MADE_LIGHTS:bool={lamps};\nconst CORE_ONLY:bool={core};\n");
    let globals = [("MADE_LIGHTS", lamps), ("CORE_ONLY", core)];

    let room_radiance_bools: &[(&str, bool)] = match fs {
        "opaquePixel" | "roomPixel" => &[("covered", false), ("clip", true), ("has_floor", true)],
        "coveredPixel" => &[("covered", true), ("clip", false), ("has_floor", true)],
        "clippedPixel" => &[("covered", true), ("clip", true), ("has_floor", true)],
        "coreWallPixel" => &[("covered", true), ("clip", false), ("has_floor", false)],
        "coreClippedPixel" => &[("covered", true), ("clip", true), ("has_floor", false)],
        "coreAlphaPixel" => &[("covered", false), ("clip", true), ("has_floor", false)],
        _ => &[],
    };

    let is_person = matches!(fs, "clothPixel" | "wispPixel");
    let is_optical = fs == "opticalPixel";
    let is_room = !room_radiance_bools.is_empty() || is_optical;

    let mut fn_bools: Vec<(&str, &[(&str, bool)])> = Vec::new();
    let mut fn_u32s: Vec<(&str, &[(&str, u32)])> = Vec::new();

    if !room_radiance_bools.is_empty() {
        fn_bools.push(("roomRadiance", room_radiance_bools));
    }

    if is_optical {
        fn_bools.push(("roomFinish", &[("optical", true)]));
        fn_u32s.push(("worked_surface", &[("id", 26)]));
    } else if !room_radiance_bools.is_empty() {
        if core {
            fn_bools.push(("roomFinish", &[("optical", false), ("worked", false)]));
        } else {
            fn_bools.push(("roomFinish", &[("optical", false)]));
        }
    }

    if is_person {
        fn_bools.push((
            "radiance",
            &[
                ("person", true),
                ("worked", false),
                ("cast_body", false),
                ("designed", false),
                ("use_ggx", false),
            ],
        ));
        if fs == "clothPixel" {
            fn_bools.push(("dressed", &[("wisp", false)]));
        } else {
            fn_bools.push(("dressed", &[("wisp", true)]));
        }
    } else if is_room {
        if core {
            fn_bools.push((
                "radiance",
                &[
                    ("person", false),
                    ("worked", false),
                    ("human", false),
                    ("skin_tone", false),
                    ("cornea", false),
                    ("cast_body", false),
                    ("designed", false),
                ],
            ));
        } else {
            fn_bools.push((
                "radiance",
                &[
                    ("person", false),
                    ("human", false),
                    ("skin_tone", false),
                    ("cornea", false),
                ],
            ));
        }
    }

    if fs == "openHorizonPixel" {
        fn_bools.push(("horizonSurface", &[("streets", false)]));
    } else if fs == "horizonPixel" {
        fn_bools.push(("horizonSurface", &[("streets", true)]));
    }

    lib.emit(&Spec {
        stage: Stage::Fragment,
        entry_point: fs,
        globals: &globals,
        fn_bools: &fn_bools,
        fn_u32s: &fn_u32s,
        prefix: &prefix,
    })
}

impl Pipelines {
    pub fn new(d: &Device, cfg: StartupConfig<'_>) -> Self {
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
        let common = layout(
            d,
            "Stage",
            &[
                uniform,
                storage,
                sampler,
                sampled,
                sampled,
                sampled,
                sampled,
                sampled,
                sampled,
                sampled,
                depth,
                comparison,
                (
                    ShaderStages::FRAGMENT,
                    BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
                sampled,
                volume,
                volume,
                sampled,
                (ShaderStages::FRAGMENT, storage.1),
                uniform,
                (
                    ShaderStages::FRAGMENT,
                    BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: false },
                        view_dimension: TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
                sampled,
            ],
        );
        let cloth = layout(d, "Wardrobe", &[sampled, sampled, uniform]);
        let glass = layout_from(
            d,
            "Planar surfaces",
            &[sampled, sampled, sampler, sampled],
            3,
        );
        let light = (ShaderStages::VERTEX_FRAGMENT, sampled.1);
        let film_depth = (ShaderStages::VERTEX_FRAGMENT, depth.1);
        let film = layout(
            d,
            "Negative",
            &[
                light, sampler, uniform, uniform, volume, film_depth, light, sampled, sampled,
                sampled, sampled, sampled,
            ],
        );
        let mip = layout(d, "Mip downsample", &[sampled, sampler]);
        let air = layout_from(d, "View through haze", &[uniform, volume, depth], 3);
        let shade = layout(d, "Beam shadows", &[depth, comparison]);
        let temporal = layout(
            d,
            "Temporal history",
            &[uniform, sampled, sampled, depth, sampled, sampler],
        );
        let remember = layout(
            d,
            "Unravelling surfaces",
            &[(ShaderStages::VERTEX, sampled.1), sampler, uniform, uniform],
        );

        let world_src = world_source();
        let fingerprint = fnv1a64(&[&world_src, GRADING_SOURCE, RESOLVE_SOURCE]);
        let cache = DiskPipelineCache::open(d, cfg.adapter, fingerprint);
        let (world, (grading, resolve)) = rayon::join(
            || Library::parse(&world_src),
            || rayon::join(|| Library::parse(GRADING_SOURCE), || Library::parse(RESOLVE_SOURCE)),
        );

        let shared = Arc::new(SharedResources {
            device: d.clone(),
            output: cfg.output,
            hdr_rgb: hdr_rgb(d),
            world,
            grading,
            resolve,
            vs_cache: Mutex::new(HashMap::new()),
            cache: cache.clone(),
            common: common.clone(),
            cloth: cloth.clone(),
            glass: glass.clone(),
            film: film.clone(),
            mip: mip.clone(),
            air: air.clone(),
            shade: shade.clone(),
            remember: remember.clone(),
            temporal: temporal.clone(),
        });

        let world_spec = |vs, fs, bindings, vertices, blend, writes, lamps, core| PipeSpec {
            family: Family::World,
            vs,
            fs,
            bindings,
            vertices,
            blend,
            writes,
            lamps,
            core,
        };
        let grading_spec = |vs, fs, bindings, blend| PipeSpec {
            family: Family::Grading,
            vs,
            fs,
            bindings,
            vertices: VertexKind::None,
            blend,
            writes: false,
            lamps: false,
            core: false,
        };

        let room = |fs, lamps, core| {
            world_spec(
                "building",
                fs,
                BindingKind::Walls,
                VertexKind::Buildings,
                None,
                true,
                lamps,
                core,
            )
        };
        let alpha_spec = |fs, lamps, core| {
            world_spec(
                "building",
                fs,
                BindingKind::Walls,
                VertexKind::Buildings,
                Some(ALPHA_KEEP),
                false,
                lamps,
                core,
            )
        };
        let costume = |fs, blend, writes, lamps| {
            world_spec(
                "person",
                fs,
                BindingKind::Wardrobe,
                VertexKind::Actors,
                blend,
                writes,
                lamps,
                true,
            )
        };

        let has_refl = cfg.reflections > 0;
        let has_rt = cfg.rt_enabled && cfg.reflections >= 2;

        // Pre-compile shared startup vertex modules once in parallel so all
        // pipelines reusing `building`, `person`, or `screen` hit the cache.
        [
            (Family::World, "building"),
            (Family::World, "person"),
            (Family::World, "personStride"),
            (Family::World, "screen"),
            (Family::World, "sprites"),
            (Family::World, "castShadow"),
            (Family::World, "objectShadow"),
            (Family::World, "valleyShadow"),
            (Family::Grading, "screen"),
            (Family::Resolve, "screen"),
        ]
        .into_par_iter()
        .for_each(|(fam, vs)| {
            let _ = shared.vertex_module(fam, vs);
        });

        // Order Tier 1 (needed on first frame / title screen) heaviest-first so
        // the longest Metal compilations start immediately on worker threads.
        let mut fg_specs: Vec<(usize, PipeSpec)> = Vec::with_capacity(40);
        let mut bg_specs: Vec<(usize, PipeSpec)> = Vec::with_capacity(32);
        let mut enqueue = |id: usize, spec: PipeSpec, foreground: bool| {
            if foreground {
                fg_specs.push((id, spec));
            } else {
                bg_specs.push((id, spec));
            }
        };

        // 0..=57: all standard pipelines
        const OPAQUE_0: usize = 0;
        const OPAQUE_1: usize = 1;
        const ALPHA_0: usize = 2;
        const ALPHA_1: usize = 3;
        const COVERED_0: usize = 4;
        const COVERED_1: usize = 5;
        const CLIPPED_0: usize = 6;
        const CLIPPED_1: usize = 7;
        const OPEN_LANDSCAPE: usize = 8;
        const LANDSCAPE: usize = 9;
        const CORE_COVERED_0: usize = 10;
        const CORE_COVERED_1: usize = 11;
        const CORE_WALL_0: usize = 12;
        const CORE_WALL_1: usize = 13;
        const CORE_CLIPPED_WALL_0: usize = 14;
        const CORE_CLIPPED_WALL_1: usize = 15;
        const CORE_CLIPPED_0: usize = 16;
        const CORE_CLIPPED_1: usize = 17;
        const CORE_ALPHA_0: usize = 18;
        const CORE_ALPHA_1: usize = 19;
        const OPTICAL_ALPHA_0: usize = 20;
        const OPTICAL_ALPHA_1: usize = 21;
        const SKIN_0: usize = 22;
        const SKIN_1: usize = 23;
        const WISPS_0: usize = 24;
        const WISPS_1: usize = 25;
        const TOWN_FRONT_0: usize = 26;
        const TOWN_FRONT_1: usize = 27;
        const TOWN_TRIM_0: usize = 28;
        const TOWN_TRIM_1: usize = 29;
        const TOWN_PIERCED: usize = 30;
        const SKY: usize = 31;
        const ROOM_DEPTH: usize = 32;
        const SKIN_DEPTH: usize = 33;
        const SKIN_STRIDE: usize = 34;
        const GLOSS: usize = 35;
        const SETTLE: usize = 36;
        const PARTICLES: usize = 37;
        const OPT_SOFT: usize = 38;
        const OPT_WIDE: usize = 39;
        const OPT_AIR: usize = 40;
        const OPT_DIFFRACTION: usize = 41;
        const DIFFUSE_GLOW: usize = 42;
        const DIFFUSE_HALO: usize = 43;
        const DOWNSAMPLE: usize = 44;
        const METER: usize = 45;
        const POST: usize = 46;
        const POST_HDR: usize = 47;
        const ULTRA_RCAS: usize = 48;
        const THRESHOLD: usize = 49;
        const SPILLWAY: usize = 50;
        const GRAINS: usize = 51;
        const IMPRINT: usize = 52;
        const TRAILS: usize = 53;
        const STARBURST: usize = 54;
        const LINKED_AIR: usize = 55;
        const BEAM_HAZE: usize = 56;
        const MOTES: usize = 57;
        const COUNT: usize = 58;

        // Heavy startup pipelines first.
        enqueue(OPAQUE_0, room("opaquePixel", false, false), true);
        enqueue(ALPHA_0, alpha_spec("roomPixel", false, false), true);
        enqueue(COVERED_0, room("coveredPixel", false, false), true);
        enqueue(CLIPPED_0, room("clippedPixel", false, false), has_refl);
        enqueue(OPEN_LANDSCAPE, room("openHorizonPixel", false, false), true);
        enqueue(CORE_COVERED_0, room("coveredPixel", false, true), true);
        enqueue(CORE_WALL_0, room("coreWallPixel", false, true), true);
        enqueue(
            CORE_CLIPPED_WALL_0,
            room("coreClippedPixel", false, true),
            has_refl,
        );
        enqueue(CORE_ALPHA_0, alpha_spec("coreAlphaPixel", false, true), true);
        enqueue(
            OPTICAL_ALPHA_0,
            alpha_spec("opticalPixel", false, false),
            true,
        );
        enqueue(SKIN_0, costume("clothPixel", None, true, false), true);
        enqueue(
            WISPS_0,
            costume("wispPixel", Some(ALPHA_KEEP), false, false),
            true,
        );
        enqueue(TOWN_FRONT_0, room("frontPixel", false, false), true);
        enqueue(TOWN_FRONT_1, room("frontClipped", false, false), has_refl);
        enqueue(TOWN_TRIM_0, room("trimPixel", false, false), true);
        enqueue(TOWN_TRIM_1, room("trimClipped", false, false), has_refl);
        enqueue(TOWN_PIERCED, room("piercedPixel", false, false), true);
        enqueue(
            POST_HDR,
            grading_spec("screen", "film_ultra", BindingKind::Film, None),
            cfg.ultra,
        );
        enqueue(
            POST,
            grading_spec("screen", "film", BindingKind::Film, None),
            !cfg.ultra,
        );
        enqueue(
            ULTRA_RCAS,
            grading_spec("screen", "ultra_rcas", BindingKind::Film, None),
            cfg.ultra,
        );
        enqueue(
            SKY,
            world_spec(
                "screen",
                "sky",
                BindingKind::CommonOnly,
                VertexKind::None,
                None,
                false,
                false,
                false,
            ),
            true,
        );
        enqueue(
            ROOM_DEPTH,
            world_spec(
                "building",
                "roomDepth",
                BindingKind::Walls,
                VertexKind::Buildings,
                None,
                true,
                false,
                false,
            ),
            true,
        );
        enqueue(
            SKIN_DEPTH,
            world_spec(
                "person",
                "clothDepth",
                BindingKind::Wardrobe,
                VertexKind::Actors,
                None,
                true,
                false,
                false,
            ),
            true,
        );
        enqueue(
            SKIN_STRIDE,
            world_spec(
                "personStride",
                "clothStride",
                BindingKind::Wardrobe,
                VertexKind::Actors,
                None,
                false,
                false,
                false,
            ),
            true,
        );
        enqueue(
            GLOSS,
            world_spec(
                "building",
                "roomGloss",
                BindingKind::Walls,
                VertexKind::Buildings,
                None,
                false,
                false,
                false,
            ),
            has_rt,
        );
        enqueue(
            SETTLE,
            PipeSpec {
                family: Family::Resolve,
                vs: "screen",
                fs: "settle",
                bindings: BindingKind::Temporal,
                vertices: VertexKind::None,
                blend: None,
                writes: false,
                lamps: false,
                core: false,
            },
            true,
        );
        enqueue(
            PARTICLES,
            world_spec(
                "sprites",
                "sparkPixel",
                BindingKind::CommonOnly,
                VertexKind::Sparks,
                Some(ADDITIVE),
                false,
                false,
                false,
            ),
            true,
        );
        enqueue(
            OPT_SOFT,
            grading_spec("screen", "soft", BindingKind::Film, None),
            true,
        );
        enqueue(
            OPT_WIDE,
            grading_spec("screen", "wide", BindingKind::Film, None),
            true,
        );
        enqueue(
            OPT_AIR,
            grading_spec("screen", "air", BindingKind::Film, None),
            true,
        );
        enqueue(
            OPT_DIFFRACTION,
            grading_spec("screen", "diffraction", BindingKind::Film, None),
            true,
        );
        enqueue(
            DIFFUSE_GLOW,
            grading_spec("screen", "diffuse_glow", BindingKind::Film, None),
            true,
        );
        enqueue(
            DIFFUSE_HALO,
            grading_spec("screen", "diffuse_halo", BindingKind::Film, None),
            true,
        );
        enqueue(
            DOWNSAMPLE,
            grading_spec("screen", "downsample", BindingKind::Mip, None),
            true,
        );
        enqueue(
            METER,
            grading_spec("screen", "meter", BindingKind::Film, Some(METER_BLEND)),
            true,
        );

        // Tier 2 (warmed on a background thread in priority order, or compiled on
        // demand if a frame uses one before warmup completes).
        enqueue(CORE_CLIPPED_0, room("clippedPixel", false, true), false);
        enqueue(
            GRAINS,
            world_spec(
                "coatGrain",
                "grainPixel",
                BindingKind::CommonOnly,
                VertexKind::Grains,
                Some(ADDITIVE),
                false,
                false,
                false,
            ),
            false,
        );
        enqueue(
            STARBURST,
            grading_spec("star", "starPixel", BindingKind::Film, Some(ADDITIVE)),
            false,
        );
        enqueue(
            IMPRINT,
            grading_spec("screen", "imprint", BindingKind::Film, None),
            false,
        );
        enqueue(
            TRAILS,
            grading_spec(
                "ghost",
                "ghostPixel",
                BindingKind::Remember,
                Some(ADDITIVE),
            ),
            false,
        );
        enqueue(
            THRESHOLD,
            world_spec(
                "threshold",
                "linkedRoom",
                BindingKind::Walls,
                VertexKind::Threshold,
                None,
                true,
                false,
                false,
            ),
            false,
        );
        enqueue(
            LINKED_AIR,
            grading_spec("screen", "linked_air", BindingKind::Film, Some(ADDITIVE)),
            false,
        );
        enqueue(
            BEAM_HAZE,
            grading_spec(
                "screen",
                "beam_haze",
                BindingKind::AirShade,
                Some(ADDITIVE),
            ),
            false,
        );
        enqueue(
            MOTES,
            world_spec(
                "mote",
                "motePixel",
                BindingKind::CommonOnly,
                VertexKind::None,
                Some(ADDITIVE),
                false,
                false,
                false,
            ),
            false,
        );
        enqueue(
            SPILLWAY,
            world_spec(
                "spillVertex",
                "spillPixel",
                BindingKind::CommonOnly,
                VertexKind::Buildings,
                Some(ALPHA_KEEP),
                false,
                false,
                false,
            ),
            false,
        );
        enqueue(LANDSCAPE, room("horizonPixel", false, false), false);
        // Crafted-lamp and spotlight (`MADE_LIGHTS=true`) variants.
        enqueue(CORE_WALL_1, room("coreWallPixel", true, true), false);
        enqueue(CORE_COVERED_1, room("coveredPixel", true, true), false);
        enqueue(
            CORE_CLIPPED_WALL_1,
            room("coreClippedPixel", true, true),
            false,
        );
        enqueue(CORE_CLIPPED_1, room("clippedPixel", true, true), false);
        enqueue(CORE_ALPHA_1, alpha_spec("coreAlphaPixel", true, true), false);
        enqueue(SKIN_1, costume("clothPixel", None, true, true), false);
        enqueue(
            WISPS_1,
            costume("wispPixel", Some(ALPHA_KEEP), false, true),
            false,
        );
        enqueue(
            OPTICAL_ALPHA_1,
            alpha_spec("opticalPixel", true, false),
            false,
        );
        enqueue(COVERED_1, room("coveredPixel", true, false), false);
        enqueue(CLIPPED_1, room("clippedPixel", true, false), false);
        enqueue(OPAQUE_1, room("opaquePixel", true, false), false);
        enqueue(ALPHA_1, alpha_spec("roomPixel", true, false), false);

        let silhouettes = |vs: &'static str,
                           vertices: VertexKind,
                           local: bool,
                           depth_format: TextureFormat| {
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
            let buffers: &[Option<VertexBufferLayout>] = match vertices {
                VertexKind::Actors => &actors,
                _ => &buildings,
            };
            let groups = [Some(&occlusion), Some(&projection)];
            let layout = d.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some(vs),
                bind_group_layouts: if local { &groups } else { &groups[..1] },
                immediate_size: 0,
            });
            let vs_mod = shared.vertex_module(Family::World, vs);
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(vs),
                layout: Some(&layout),
                vertex: VertexState {
                    module: &vs_mod,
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
                cache: cache.as_ref().map(|c| &c.cache),
            })
        };

        let scope = d.push_error_scope(ErrorFilter::Validation);
        let (fg_built, (cast_shadow, (object_shadow, valley_shadow))) = rayon::join(
            || {
                fg_specs
                    .into_par_iter()
                    .map(|(id, spec)| (id, shared.build(spec)))
                    .collect::<Vec<_>>()
            },
            || {
                rayon::join(
                    || silhouettes("castShadow", VertexKind::Actors, true, DEPTH),
                    || {
                        rayon::join(
                            || silhouettes("objectShadow", VertexKind::Buildings, true, DEPTH),
                            || {
                                silhouettes(
                                    "valleyShadow",
                                    VertexKind::Buildings,
                                    false,
                                    VALLEY_DEPTH,
                                )
                            },
                        )
                    },
                )
            },
        );
        if let Some(e) = pollster::block_on(scope.pop()) {
            panic!("Cannot compile the rendering pipeline: {e}");
        }
        if let Some(ref c) = cache {
            c.persist();
        }

        let mut direct: [Option<RenderPipeline>; COUNT] = std::array::from_fn(|_| None);
        for (id, pipe) in fg_built {
            direct[id] = Some(pipe);
        }

        let mut ready: [Option<ReadyPipeline>; COUNT] = std::array::from_fn(|_| None);
        let mut warmup_jobs = Vec::with_capacity(bg_specs.len());
        for (id, spec) in bg_specs {
            let shared_bg = Arc::clone(&shared);
            let rp = ReadyPipeline::deferred(move || shared_bg.build(spec));
            warmup_jobs.push(Arc::clone(&rp.0));
            ready[id] = Some(rp);
        }

        let room_depth = direct[ROOM_DEPTH].take().expect("foreground pipeline");
        let skin_depth = direct[SKIN_DEPTH].take().expect("foreground pipeline");
        let skin_stride = direct[SKIN_STRIDE].take().expect("foreground pipeline");
        let settle = direct[SETTLE].take().expect("foreground pipeline");
        let sky = direct[SKY].take().expect("foreground pipeline");
        let particles = direct[PARTICLES].take().expect("foreground pipeline");
        let optical = [
            direct[OPT_SOFT].take().expect("foreground pipeline"),
            direct[OPT_WIDE].take().expect("foreground pipeline"),
            direct[OPT_AIR].take().expect("foreground pipeline"),
            direct[OPT_DIFFRACTION].take().expect("foreground pipeline"),
        ];
        let diffuse_glow = direct[DIFFUSE_GLOW].take().expect("foreground pipeline");
        let diffuse_halo = direct[DIFFUSE_HALO].take().expect("foreground pipeline");
        let downsample = direct[DOWNSAMPLE].take().expect("foreground pipeline");
        let meter = direct[METER].take().expect("foreground pipeline");

        let mut take_ready = |id: usize| match ready[id].take() {
            Some(rp) => rp,
            None => ReadyPipeline::ready(direct[id].take().expect("pipeline")),
        };

        Self {
            occlusion,
            projection,
            cast_shadow,
            object_shadow,
            valley_shadow,
            common,
            cloth,
            glass,
            film,
            opaque: [take_ready(OPAQUE_0), take_ready(OPAQUE_1)],
            landscape: take_ready(LANDSCAPE),
            open_landscape: take_ready(OPEN_LANDSCAPE),
            town_front: [take_ready(TOWN_FRONT_0), take_ready(TOWN_FRONT_1)],
            town_trim: [take_ready(TOWN_TRIM_0), take_ready(TOWN_TRIM_1)],
            town_pierced: take_ready(TOWN_PIERCED),
            covered: [take_ready(COVERED_0), take_ready(COVERED_1)],
            core_covered: [take_ready(CORE_COVERED_0), take_ready(CORE_COVERED_1)],
            core_wall: [take_ready(CORE_WALL_0), take_ready(CORE_WALL_1)],
            room_depth,
            skin_depth,
            skin_stride,
            gloss: take_ready(GLOSS),
            temporal,
            settle,
            clipped: [take_ready(CLIPPED_0), take_ready(CLIPPED_1)],
            core_clipped: [take_ready(CORE_CLIPPED_0), take_ready(CORE_CLIPPED_1)],
            core_clipped_wall: [
                take_ready(CORE_CLIPPED_WALL_0),
                take_ready(CORE_CLIPPED_WALL_1),
            ],
            threshold: take_ready(THRESHOLD),
            skin: [take_ready(SKIN_0), take_ready(SKIN_1)],
            wisps: [take_ready(WISPS_0), take_ready(WISPS_1)],
            alpha: [take_ready(ALPHA_0), take_ready(ALPHA_1)],
            core_alpha: [take_ready(CORE_ALPHA_0), take_ready(CORE_ALPHA_1)],
            optical_alpha: [take_ready(OPTICAL_ALPHA_0), take_ready(OPTICAL_ALPHA_1)],
            spillway: take_ready(SPILLWAY),
            sky,
            particles,
            grains: take_ready(GRAINS),
            optical,
            diffuse_glow,
            diffuse_halo,
            mip,
            downsample,
            starburst: take_ready(STARBURST),
            meter,
            linked_air: take_ready(LINKED_AIR),
            air,
            shade,
            beam_haze: take_ready(BEAM_HAZE),
            motes: take_ready(MOTES),
            remember,
            imprint: take_ready(IMPRINT),
            trails: take_ready(TRAILS),
            post: take_ready(POST),
            post_hdr: take_ready(POST_HDR),
            ultra_rcas: take_ready(ULTRA_RCAS),
            warmup: WarmupQueue {
                cancelled: Arc::new(AtomicBool::new(false)),
                jobs: Mutex::new(Some(warmup_jobs)),
                cache,
            },
        }
    }

    /// Begin compiling rare and secondary pipelines on a background thread.
    pub fn start_warmup(&self) {
        self.warmup.start();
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

    #[test]
    fn world_shader_pruning_strips_unreachable_families() {
        let src = world_source();
        let lib = Library::parse(&src);

        let core_wall = emit_world_fragment(&lib, "coreWallPixel", false, true);
        assert!(
            core_wall.len() < src.len() / 4,
            "coreWallPixel should drop >75% of monolithic WGSL ({} vs {})",
            core_wall.len(),
            src.len()
        );
        assert!(!core_wall.contains("fn palais("));
        assert!(!core_wall.contains("fn waterloop_pixel("));
        assert!(!core_wall.contains("fn vista_light("));
        assert!(!core_wall.contains("fn worked_surface("));
        assert!(!core_wall.contains("fn hair_lobes("));
        assert!(!core_wall.contains("fn practical_light("));
        assert!(!core_wall.contains("fn marble_floor("));

        let covered = emit_world_fragment(&lib, "coveredPixel", false, false);
        assert!(!covered.contains("fn vista_light("));
        assert!(!covered.contains("fn march_flame("));
        assert!(!covered.contains("fn hair_lobes("));
        assert!(!covered.contains("fn practical_light("));

        let optical = emit_world_fragment(&lib, "opticalPixel", false, false);
        assert!(!optical.contains("fn canvas_weave("));
        assert!(!optical.contains("fn garden_surface("));
        assert!(!optical.contains("fn surface_tint("));

        let open_horizon = emit_world_fragment(&lib, "openHorizonPixel", false, false);
        assert!(open_horizon.contains("fn vista_light("));
        assert!(!open_horizon.contains("fn street_material("));

        let cloth = emit_world_fragment(&lib, "clothPixel", false, true);
        assert!(cloth.contains("fn hair_lobes("));
        assert!(!cloth.contains("fn blown_glass("));
        assert!(!cloth.contains("fn practical_light("));
        assert!(!cloth.contains("fn boulevard_glint("));

        let depth = emit_world_fragment(&lib, "roomDepth", false, false);
        assert!(depth.len() < 6000, "roomDepth too large: {}", depth.len());
    }
}
