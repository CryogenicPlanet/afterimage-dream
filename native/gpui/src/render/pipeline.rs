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
    pub quay: [ReadyPipeline; 2],
    pub covered: [ReadyPipeline; 2],
    pub core_floor: [ReadyPipeline; 2],
    pub core_arch: [ReadyPipeline; 2],
    pub core_carpet: [ReadyPipeline; 2],
    pub core_wall: [ReadyPipeline; 2],
    pub room_depth: RenderPipeline,
    pub room_depth_solid: RenderPipeline,
    pub skin_depth: RenderPipeline,
    pub skin_depth_clipped: RenderPipeline,
    pub skin_stride: RenderPipeline,
    pub skin_stride_core: RenderPipeline,
    pub skin_stride_solid: RenderPipeline,
    pub still: RenderPipeline,
    pub gloss: ReadyPipeline,
    pub temporal: BindGroupLayout,
    pub settle: ComputePipeline,
    pub clipped: [ReadyPipeline; 2],
    pub core_clipped: [ReadyPipeline; 2],
    pub core_clipped_wall: [ReadyPipeline; 2],
    pub threshold: ReadyPipeline,
    pub skin: [ReadyPipeline; 2],
    pub skin_solid: [ReadyPipeline; 2],
    pub wisps: [ReadyPipeline; 2],
    pub tulle: [ReadyPipeline; 2],
    pub alpha: [ReadyPipeline; 2],
    pub core_alpha: [ReadyPipeline; 2],
    pub optical_alpha: [ReadyPipeline; 2],
    pub shadow_decal: ReadyPipeline,
    pub pane_alpha: [ReadyPipeline; 2],
    pub crystal_alpha: ReadyPipeline,
    pub tableware_alpha: [ReadyPipeline; 2],
    pub water_alpha: [ReadyPipeline; 2],
    pub flame_alpha: ReadyPipeline,
    pub scorch_alpha: ReadyPipeline,
    pub fire_smoke_alpha: ReadyPipeline,
    pub surface_fire_alpha: ReadyPipeline,
    pub spillway: ReadyPipeline,
    pub town_paths: BindGroupLayout,
    pub town_life: ReadyPipeline,
    pub town_life_fx: ReadyPipeline,
    pub town_life_glow: ReadyPipeline,
    pub sky: RenderPipeline,
    pub particles: RenderPipeline,
    pub grains: ReadyPipeline,
    pub optical: [RenderPipeline; 4],
    pub diffuse_glow: RenderPipeline,
    pub diffuse_halo: RenderPipeline,
    pub mip: BindGroupLayout,
    pub downsample: RenderPipeline,
    pub starburst: ReadyPipeline,
    pub meter_out: BindGroupLayout,
    pub meter: ComputePipeline,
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
    /// The passes of anamorphic.wgsl, in order of appearance in `Glass::expose`.
    pub anamorphic: [ReadyPipeline; 8],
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

/// Compile WGSL of ours without the counter wgpu adds to every loop, nor on a Mac
/// the state it keeps for every ray query. They cost an Ultra frame about 0.4 ms.
pub(super) fn own_shader(d: &wgpu::Device, desc: ShaderModuleDescriptor<'_>) -> wgpu::ShaderModule {
    let checks = wgpu::ShaderRuntimeChecks {
        force_loop_bounding: false,
        ray_query_initialization_tracking: !cfg!(target_os = "macos"),
        ..wgpu::ShaderRuntimeChecks::checked()
    };
    // SAFETY: every loop in these sources ends (a counted `for`, a shrinking bit
    // mask, or a ray query running out of candidates), and every query is
    // initialised before it proceeds. Bounds and division checks stay on.
    unsafe { d.create_shader_module_trusted(desc, checks) }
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
            include_str!("glass.wgsl"),
            "\n",
            include_str!("fountain.wgsl"),
            "\n",
            include_str!("hotel.wgsl"),
            "\n",
            include_str!("textiles.wgsl"),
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
            include_str!("traces.wgsl"),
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
    )
}

const GRADING_SOURCE: &str = concat!(
    include_str!("frame.wgsl"),
    "\n",
    include_str!("film.wgsl"),
    "\n",
    include_str!("optics.wgsl"),
    "\n",
    include_str!("anamorphic.wgsl"),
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
}

#[derive(Clone, Copy)]
enum VertexKind {
    None,
    Buildings,
    Actors,
    Sparks,
    Threshold,
}

#[derive(Clone, Copy)]
enum BindingKind {
    Walls,
    Wardrobe,
    TownLife,
    CommonOnly,
    Film,
    Mip,
    AirShade,
    Remember,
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
    town_paths: BindGroupLayout,
    film: BindGroupLayout,
    meter_out: BindGroupLayout,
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
        }
    }

    fn vertex_module(&self, family: Family, vs: &'static str) -> Arc<ShaderModule> {
        let key = (family as u8, vs);
        if let Some(m) = self.vs_cache.lock().unwrap().get(&key).cloned() {
            return m;
        }
        let source = emit_vertex(self.library(family), vs);
        let module = Arc::new(own_shader(
            &self.device,
            ShaderModuleDescriptor {
                label: Some(vs),
                source: ShaderSource::Wgsl(source.into()),
            },
        ));
        let mut cache = self.vs_cache.lock().unwrap();
        Arc::clone(cache.entry(key).or_insert(module))
    }

    fn fragment_module(&self, spec: PipeSpec) -> ShaderModule {
        let source = emit_fragment(self.library(spec.family), spec);
        own_shader(
            &self.device,
            ShaderModuleDescriptor {
                label: Some(spec.fs),
                source: ShaderSource::Wgsl(source.into()),
            },
        )
    }

    fn compute_meter(&self) -> ComputePipeline {
        let source = emit_compute(&self.grading, "meter");
        let module = own_shader(
            &self.device,
            ShaderModuleDescriptor {
                label: Some("meter"),
                source: ShaderSource::Wgsl(source.into()),
            },
        );
        let layout = self
            .device
            .create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("meter"),
                bind_group_layouts: &[Some(&self.film), Some(&self.meter_out)],
                immediate_size: 0,
            });
        self.device
            .create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some("meter"),
                layout: Some(&layout),
                module: &module,
                entry_point: Some("meter"),
                compilation_options: Default::default(),
                cache: self.cache.as_ref().map(|c| &c.cache),
            })
    }

    fn compute_settle(&self) -> ComputePipeline {
        let source = emit_compute(&self.resolve, "settle");
        let module = own_shader(
            &self.device,
            ShaderModuleDescriptor {
                label: Some("settle"),
                source: ShaderSource::Wgsl(source.into()),
            },
        );
        let layout = self
            .device
            .create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("settle"),
                bind_group_layouts: &[Some(&self.temporal)],
                immediate_size: 0,
            });
        self.device
            .create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some("settle"),
                layout: Some(&layout),
                module: &module,
                entry_point: Some("settle"),
                compilation_options: Default::default(),
                cache: self.cache.as_ref().map(|c| &c.cache),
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
                | "diffuse_glow"
                | "diffuse_halo"
                | "downsample"
                | "air"
                | "beam_haze"
                | "imprint"
                | "diffraction"
                | "starPixel"
                | "alfa_spark"
                | "alfa_streak"
                | "alfa_reduce"
                | "alfa_veil"
                | "alfa_stray"
                | "alfa_prefilter"
                | "alfa_gather"
                | "alfa_compose"
        );
        let finish = matches!(spec.fs, "film" | "ultra_rcas");
        let prepassed = matches!(
            spec.fs,
            "coveredPixel"
                | "clippedPixel"
                | "coreWallPixel"
                | "coreClippedPixel"
                | "coreArchPixel"
                | "coreFloorPixel"
                | "coreCarpetPixel"
                | "solidClothPixel"
        );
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
            VertexKind::Sparks => &sparks,
            VertexKind::Threshold => &threshold_buf,
        };

        let walls = [Some(&self.common), Some(&self.glass)];
        let wardrobe = [Some(&self.common), Some(&self.cloth)];
        let town_life = [Some(&self.common), Some(&self.town_paths)];
        let common_only = [Some(&self.common)];
        let film_bg = [Some(&self.film)];
        let mip_bg = [Some(&self.mip)];
        let air_shade = [Some(&self.air), Some(&self.shade)];
        let remember_bg = [Some(&self.remember)];

        let bindings: &[Option<&BindGroupLayout>] = match spec.bindings {
            BindingKind::Walls => &walls,
            BindingKind::Wardrobe => &wardrobe,
            BindingKind::TownLife => &town_life,
            BindingKind::CommonOnly => &common_only,
            BindingKind::Film => &film_bg,
            BindingKind::Mip => &mip_bg,
            BindingKind::AirShade => &air_shade,
            BindingKind::Remember => &remember_bg,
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
            } else if matches!(
                spec.fs,
                "clothStride" | "coreClothStride" | "solidClothStride" | "roomGloss" | "stillDepth"
            ) {
                STRIDE
            } else if matches!(
                spec.fs,
                "wide"
                    | "diffuse_glow"
                    | "diffuse_halo"
                    | "diffraction"
                    | "starPixel"
                    | "alfa_spark"
                    | "alfa_streak"
                    | "alfa_reduce"
                    | "alfa_veil"
                    | "alfa_stray"
            ) {
                self.hdr_rgb
            } else {
                HDR
            },
            blend: spec.blend,
            write_mask: ColorWrites::ALL,
        })];
        let air_targets = [
            Some(ColorTargetState {
                format: HDR,
                blend: spec.blend,
                write_mask: ColorWrites::ALL,
            }),
            Some(ColorTargetState {
                format: TextureFormat::R16Float,
                blend: None,
                write_mask: ColorWrites::RED,
            }),
        ];
        self.device
            .create_render_pipeline(&RenderPipelineDescriptor {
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
                    depth_write_enabled: Some(spec.writes && !prepassed),
                    depth_compare: Some(if spec.fs == "sky" || prepassed {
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
                    targets: if matches!(spec.fs, "roomDepth" | "clothDepth" | "clothDepthClipped")
                    {
                        &[]
                    } else if spec.fs == "air" {
                        &air_targets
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

fn emit_vertex(lib: &Library, vs: &str) -> String {
    lib.emit(&Spec {
        stage: Stage::Vertex,
        entry_point: vs,
        globals: &[],
        fn_bools: &[],
        fn_u32s: &[],
        prefix: "",
    })
}

fn emit_compute(lib: &Library, cs: &str) -> String {
    lib.emit(&Spec {
        stage: Stage::Compute,
        entry_point: cs,
        globals: &[],
        fn_bools: &[],
        fn_u32s: &[],
        prefix: "",
    })
}

fn emit_fragment(lib: &Library, spec: PipeSpec) -> String {
    match spec.family {
        Family::World => emit_world_fragment(lib, spec.fs, spec.lamps, spec.core),
        Family::Grading => lib.emit(&Spec {
            stage: Stage::Fragment,
            entry_point: spec.fs,
            globals: &[],
            fn_bools: &[],
            fn_u32s: &[],
            prefix: "",
        }),
    }
}

fn emit_world_fragment(lib: &Library, fs: &str, lamps: bool, core: bool) -> String {
    let prefix = format!("const MADE_LIGHTS:bool={lamps};\nconst CORE_ONLY:bool={core};\n");
    let globals = [("MADE_LIGHTS", lamps), ("CORE_ONLY", core)];

    let room_radiance_bools: &[(&str, bool)] = match fs {
        "opaquePixel" | "roomPixel" => &[
            ("covered", false),
            ("clip", true),
            ("has_floor", true),
            ("carpet", true),
        ],
        "coveredPixel" => &[
            ("covered", true),
            ("clip", false),
            ("has_floor", true),
            ("carpet", true),
        ],
        "clippedPixel" => &[
            ("covered", true),
            ("clip", true),
            ("has_floor", true),
            ("carpet", true),
        ],
        "coreWallPixel" => &[
            ("covered", true),
            ("clip", false),
            ("has_floor", false),
            ("carpet", false),
        ],
        "coreClippedPixel" => &[
            ("covered", true),
            ("clip", true),
            ("has_floor", false),
            ("carpet", false),
        ],
        "coreAlphaPixel" | "tablewarePixel" => &[
            ("covered", false),
            ("clip", true),
            ("has_floor", false),
            ("carpet", false),
        ],
        _ => &[],
    };

    let is_costume = matches!(fs, "clothPixel" | "wispPixel");
    let is_solid_costume = fs == "solidClothPixel";
    let is_tulle = fs == "tullePixel";
    let is_optical = fs == "opticalPixel";
    let is_specialized_core = matches!(
        fs,
        "coreArchPixel" | "coreFloorPixel" | "coreCarpetPixel" | "paneAlphaPixel" | "waterPixel"
    );
    let is_room = !room_radiance_bools.is_empty() || is_optical || is_specialized_core;

    let mut fn_bools: Vec<(&str, &[(&str, bool)])> = Vec::new();
    let mut fn_u32s: Vec<(&str, &[(&str, u32)])> = Vec::new();

    if !room_radiance_bools.is_empty() {
        fn_bools.push(("roomRadiance", room_radiance_bools));
    }

    if is_optical {
        fn_bools.push(("roomFinish", &[("optical", true), ("carpet", false)]));
        fn_u32s.push(("worked_surface", &[("id", 26)]));
    } else if !room_radiance_bools.is_empty() {
        let no_carpet = matches!(
            fs,
            "coreWallPixel" | "coreClippedPixel" | "coreAlphaPixel" | "tablewarePixel"
        );
        match (core, no_carpet) {
            (true, true) => {
                fn_bools.push((
                    "roomFinish",
                    &[("optical", false), ("worked", false), ("carpet", false)],
                ));
            }
            (true, false) => {
                fn_bools.push(("roomFinish", &[("optical", false), ("worked", false)]));
            }
            (false, _) => {
                fn_bools.push(("roomFinish", &[("optical", false)]));
            }
        }
    }

    if is_solid_costume {
        fn_bools.push((
            "radiance",
            &[
                ("person", true),
                ("worked", false),
                ("cast_body", false),
                ("designed", false),
                ("use_ggx", false),
                ("car_coat", false),
                ("has_hair", false),
                ("coach_finish", false),
            ],
        ));
        fn_bools.push(("abroad", &[("has_hair", false)]));
        fn_bools.push(("dressed", &[("wisp", false), ("solid", true)]));
    } else if is_costume {
        fn_bools.push((
            "radiance",
            &[
                ("person", true),
                ("worked", false),
                ("cast_body", false),
                ("designed", false),
                ("use_ggx", false),
                ("car_coat", false),
                ("coach_finish", false),
            ],
        ));
        if fs == "clothPixel" {
            fn_bools.push(("dressed", &[("wisp", false), ("solid", false)]));
        } else {
            fn_bools.push(("dressed", &[("wisp", true), ("solid", false)]));
        }
    } else if is_tulle {
        fn_bools.push((
            "radiance",
            &[
                ("person", true),
                ("worked", false),
                ("human", true),
                ("cast_body", false),
                ("designed", false),
                ("use_ggx", false),
                ("skin_tone", false),
                ("cornea", false),
                ("car_coat", false),
                ("has_hair", false),
                ("coach_finish", false),
            ],
        ));
        // tullePixel always sets lit.params.w = 24. (veil mesh), so hair (22),
        // satin (23), wool/velvet (25/29) and cut.closed are unreachable.
        fn_u32s.push(("radiance", &[("style", 24)]));
    } else if is_room {
        if core {
            if is_specialized_core {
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
                        ("car_coat", false),
                        ("coach_finish", false),
                    ],
                ));
            } else {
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
                        ("car_coat", false),
                    ],
                ));
            }
            if fs == "coreFloorPixel" {
                fn_u32s.push(("radiance", &[("style", 1)]));
            } else if fs == "paneAlphaPixel" {
                fn_u32s.push(("radiance", &[("style", 0)]));
            } else if fs == "waterPixel" {
                fn_u32s.push(("radiance", &[("style", 100)]));
            }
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

// Render pipeline slot indices shared by `render_spec_catalog` and `Pipelines::new`.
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
const CORE_FLOOR_0: usize = 10;
const CORE_FLOOR_1: usize = 11;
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
const TULLE_0: usize = 26;
const TULLE_1: usize = 27;
const TOWN_FRONT_0: usize = 28;
const TOWN_FRONT_1: usize = 29;
const TOWN_TRIM_0: usize = 30;
const TOWN_TRIM_1: usize = 31;
const TOWN_PIERCED: usize = 32;
const QUAY_0: usize = 33;
const QUAY_1: usize = 34;
const TOWN_LIFE: usize = 35;
const TOWN_LIFE_FX: usize = 36;
const TOWN_LIFE_GLOW: usize = 37;
const SKY: usize = 38;
const ROOM_DEPTH: usize = 39;
const SKIN_DEPTH: usize = 40;
const SKIN_STRIDE: usize = 41;
const GLOSS: usize = 42;
const PARTICLES: usize = 43;
const OPT_SOFT: usize = 44;
const OPT_WIDE: usize = 45;
const OPT_AIR: usize = 46;
const OPT_DIFFRACTION: usize = 47;
const DIFFUSE_GLOW: usize = 48;
const DIFFUSE_HALO: usize = 49;
const DOWNSAMPLE: usize = 50;
const POST: usize = 51;
const POST_HDR: usize = 52;
const ULTRA_RCAS: usize = 53;
const THRESHOLD: usize = 54;
const SPILLWAY: usize = 55;
const GRAINS: usize = 56;
const IMPRINT: usize = 57;
const TRAILS: usize = 58;
const STARBURST: usize = 59;
const BEAM_HAZE: usize = 60;
const MOTES: usize = 61;
const CORE_ARCH_0: usize = 62;
const CORE_ARCH_1: usize = 63;
const CORE_CARPET_0: usize = 64;
const CORE_CARPET_1: usize = 65;
const SHADOW_DECAL: usize = 66;
const PANE_ALPHA_0: usize = 67;
const PANE_ALPHA_1: usize = 68;
const CRYSTAL_ALPHA: usize = 69;
const SKIN_DEPTH_CLIPPED: usize = 70;
const SKIN_STRIDE_SOLID: usize = 71;
const SKIN_SOLID_0: usize = 72;
const SKIN_SOLID_1: usize = 73;
const FLAME_ALPHA: usize = 74;
const SCORCH_ALPHA: usize = 75;
const FIRE_SMOKE_ALPHA: usize = 76;
const SURFACE_FIRE_ALPHA: usize = 77;
const ALFA_SPARK: usize = 78;
const ALFA_STREAK: usize = 79;
const ALFA_REDUCE: usize = 80;
const ALFA_VEIL: usize = 81;
const ALFA_STRAY: usize = 82;
const ALFA_PREFILTER: usize = 83;
const ALFA_GATHER: usize = 84;
const ALFA_COMPOSE: usize = 85;
const SKIN_STRIDE_CORE: usize = 86;
const STILL: usize = 87;
const TABLEWARE_ALPHA_0: usize = 88;
const TABLEWARE_ALPHA_1: usize = 89;
const WATER_ALPHA_0: usize = 90;
const WATER_ALPHA_1: usize = 91;
const RENDER_SPEC_COUNT: usize = 92;

fn render_spec_catalog(has_refl: bool, has_rt: bool, ultra: bool) -> Vec<(usize, PipeSpec, bool)> {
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
    let tulle_spec = |lamps| {
        world_spec(
            "tulle",
            "tullePixel",
            BindingKind::Wardrobe,
            VertexKind::None,
            Some(ALPHA_KEEP),
            false,
            lamps,
            true,
        )
    };

    // Ordered heaviest-first within Tier 1 (needed for frame 1 / title screen),
    // followed by Tier 2 (warmed on a background thread or compiled on demand).
    vec![
        (OPAQUE_0, room("opaquePixel", false, false), true),
        (ALPHA_0, alpha_spec("roomPixel", false, false), true),
        (COVERED_0, room("coveredPixel", false, false), true),
        (CLIPPED_0, room("clippedPixel", false, false), has_refl),
        (OPEN_LANDSCAPE, room("openHorizonPixel", false, false), true),
        (CORE_FLOOR_0, room("coreFloorPixel", false, true), true),
        (CORE_ARCH_0, room("coreArchPixel", false, true), true),
        (CORE_CARPET_0, room("coreCarpetPixel", false, true), true),
        (CORE_WALL_0, room("coreWallPixel", false, true), true),
        (
            CORE_CLIPPED_WALL_0,
            room("coreClippedPixel", false, true),
            has_refl,
        ),
        (
            CORE_ALPHA_0,
            alpha_spec("coreAlphaPixel", false, true),
            true,
        ),
        (
            SHADOW_DECAL,
            alpha_spec("shadowDecalPixel", false, true),
            true,
        ),
        (
            PANE_ALPHA_0,
            alpha_spec("paneAlphaPixel", false, true),
            true,
        ),
        (
            CRYSTAL_ALPHA,
            alpha_spec("crystalAlphaPixel", false, true),
            true,
        ),
        (
            TABLEWARE_ALPHA_0,
            alpha_spec("tablewarePixel", false, true),
            true,
        ),
        (WATER_ALPHA_0, alpha_spec("waterPixel", false, true), true),
        (
            OPTICAL_ALPHA_0,
            alpha_spec("opticalPixel", false, false),
            true,
        ),
        (SKIN_0, costume("clothPixel", None, true, false), true),
        (
            SKIN_SOLID_0,
            costume("solidClothPixel", None, false, false),
            true,
        ),
        (
            WISPS_0,
            costume("wispPixel", Some(ALPHA_KEEP), false, false),
            true,
        ),
        (TULLE_0, tulle_spec(false), true),
        (TOWN_FRONT_0, room("frontPixel", false, false), true),
        (TOWN_FRONT_1, room("frontClipped", false, false), has_refl),
        (TOWN_TRIM_0, room("trimPixel", false, false), true),
        (TOWN_TRIM_1, room("trimClipped", false, false), has_refl),
        (TOWN_PIERCED, room("piercedPixel", false, false), true),
        (QUAY_0, room("quayPixel", false, false), true),
        (QUAY_1, room("quayClipped", false, false), has_refl),
        (
            TOWN_LIFE,
            world_spec(
                "townLifeVertex",
                "townLifePixel",
                BindingKind::TownLife,
                VertexKind::Buildings,
                None,
                true,
                false,
                false,
            ),
            true,
        ),
        (
            TOWN_LIFE_FX,
            world_spec(
                "townFxVertex",
                "townFxPixel",
                BindingKind::TownLife,
                VertexKind::Buildings,
                Some(ALPHA_KEEP),
                false,
                false,
                false,
            ),
            true,
        ),
        (
            TOWN_LIFE_GLOW,
            world_spec(
                "townFxVertex",
                "townFxPixel",
                BindingKind::TownLife,
                VertexKind::Buildings,
                Some(ADDITIVE),
                false,
                false,
                false,
            ),
            true,
        ),
        (
            POST_HDR,
            grading_spec("screen", "film_ultra", BindingKind::Film, None),
            ultra,
        ),
        (
            POST,
            grading_spec("screen", "film", BindingKind::Film, None),
            !ultra,
        ),
        (
            ULTRA_RCAS,
            grading_spec("screen", "ultra_rcas", BindingKind::Film, None),
            ultra,
        ),
        (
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
        ),
        (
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
        ),
        (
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
        ),
        (
            SKIN_DEPTH_CLIPPED,
            world_spec(
                "person",
                "clothDepthClipped",
                BindingKind::Wardrobe,
                VertexKind::Actors,
                None,
                true,
                false,
                false,
            ),
            true,
        ),
        (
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
        ),
        (
            SKIN_STRIDE_SOLID,
            world_spec(
                "personStride",
                "solidClothStride",
                BindingKind::Wardrobe,
                VertexKind::Actors,
                None,
                true,
                false,
                false,
            ),
            true,
        ),
        (
            SKIN_STRIDE_CORE,
            world_spec(
                "personStride",
                "coreClothStride",
                BindingKind::Wardrobe,
                VertexKind::Actors,
                None,
                true,
                false,
                false,
            ),
            true,
        ),
        (
            STILL,
            world_spec(
                "building",
                "stillDepth",
                BindingKind::Walls,
                VertexKind::Buildings,
                None,
                true,
                false,
                false,
            ),
            true,
        ),
        (
            GLOSS,
            world_spec(
                "building",
                "roomGloss",
                BindingKind::Walls,
                VertexKind::Buildings,
                None,
                true,
                false,
                false,
            ),
            has_rt,
        ),
        (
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
        ),
        (
            OPT_SOFT,
            grading_spec("screen", "soft", BindingKind::Film, None),
            true,
        ),
        (
            OPT_WIDE,
            grading_spec("screen", "wide", BindingKind::Film, None),
            true,
        ),
        (
            OPT_AIR,
            grading_spec("screen", "air", BindingKind::Film, None),
            true,
        ),
        (
            OPT_DIFFRACTION,
            grading_spec("screen", "diffraction", BindingKind::Film, None),
            true,
        ),
        (
            DIFFUSE_GLOW,
            grading_spec("screen", "diffuse_glow", BindingKind::Film, None),
            true,
        ),
        (
            DIFFUSE_HALO,
            grading_spec("screen", "diffuse_halo", BindingKind::Film, None),
            true,
        ),
        (
            DOWNSAMPLE,
            grading_spec("screen", "downsample", BindingKind::Mip, None),
            true,
        ),
        // Tier 2: rare scenes, effects and crafted-lamp (`MADE_LIGHTS=true`) variants.
        (CORE_CLIPPED_0, room("clippedPixel", false, true), false),
        (
            GRAINS,
            world_spec(
                "coatGrain",
                "grainPixel",
                BindingKind::CommonOnly,
                VertexKind::Actors,
                Some(ADDITIVE),
                false,
                false,
                false,
            ),
            false,
        ),
        (
            STARBURST,
            grading_spec("star", "starPixel", BindingKind::Film, Some(ADDITIVE)),
            false,
        ),
        (
            IMPRINT,
            grading_spec("screen", "imprint", BindingKind::Film, None),
            false,
        ),
        (
            TRAILS,
            grading_spec("ghost", "ghostPixel", BindingKind::Remember, Some(ADDITIVE)),
            false,
        ),
        (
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
        ),
        (
            BEAM_HAZE,
            grading_spec("screen", "beam_haze", BindingKind::AirShade, Some(ADDITIVE)),
            false,
        ),
        (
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
        ),
        (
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
        ),
        (LANDSCAPE, room("horizonPixel", false, false), false),
        (CORE_WALL_1, room("coreWallPixel", true, true), false),
        (CORE_FLOOR_1, room("coreFloorPixel", true, true), false),
        (CORE_ARCH_1, room("coreArchPixel", true, true), false),
        (CORE_CARPET_1, room("coreCarpetPixel", true, true), false),
        (
            CORE_CLIPPED_WALL_1,
            room("coreClippedPixel", true, true),
            false,
        ),
        (CORE_CLIPPED_1, room("clippedPixel", true, true), false),
        (
            CORE_ALPHA_1,
            alpha_spec("coreAlphaPixel", true, true),
            false,
        ),
        (
            PANE_ALPHA_1,
            alpha_spec("paneAlphaPixel", true, true),
            false,
        ),
        (
            TABLEWARE_ALPHA_1,
            alpha_spec("tablewarePixel", true, true),
            false,
        ),
        (WATER_ALPHA_1, alpha_spec("waterPixel", true, true), false),
        (SKIN_1, costume("clothPixel", None, true, true), false),
        (
            SKIN_SOLID_1,
            costume("solidClothPixel", None, false, true),
            false,
        ),
        (
            WISPS_1,
            costume("wispPixel", Some(ALPHA_KEEP), false, true),
            false,
        ),
        (TULLE_1, tulle_spec(true), false),
        (
            OPTICAL_ALPHA_1,
            alpha_spec("opticalPixel", true, false),
            false,
        ),
        (COVERED_1, room("coveredPixel", true, false), false),
        (CLIPPED_1, room("clippedPixel", true, false), false),
        (OPAQUE_1, room("opaquePixel", true, false), false),
        (ALPHA_1, alpha_spec("roomPixel", true, false), false),
        (
            FLAME_ALPHA,
            alpha_spec("flameAlphaPixel", false, true),
            false,
        ),
        (
            SCORCH_ALPHA,
            alpha_spec("scorchAlphaPixel", false, true),
            false,
        ),
        (
            FIRE_SMOKE_ALPHA,
            alpha_spec("fireSmokePixel", false, true),
            false,
        ),
        (
            SURFACE_FIRE_ALPHA,
            alpha_spec("surfaceFirePixel", false, true),
            false,
        ),
        (
            ALFA_SPARK,
            grading_spec("screen", "alfa_spark", BindingKind::Film, None),
            false,
        ),
        (
            ALFA_STREAK,
            grading_spec("screen", "alfa_streak", BindingKind::Film, None),
            false,
        ),
        (
            ALFA_REDUCE,
            grading_spec("screen", "alfa_reduce", BindingKind::Film, None),
            false,
        ),
        (
            ALFA_VEIL,
            grading_spec("screen", "alfa_veil", BindingKind::Film, None),
            false,
        ),
        (
            ALFA_STRAY,
            grading_spec("screen", "alfa_stray", BindingKind::Film, None),
            false,
        ),
        (
            ALFA_PREFILTER,
            grading_spec("screen", "alfa_prefilter", BindingKind::Film, None),
            false,
        ),
        (
            ALFA_GATHER,
            grading_spec("screen", "alfa_gather", BindingKind::Film, None),
            false,
        ),
        (
            ALFA_COMPOSE,
            grading_spec("screen", "alfa_compose", BindingKind::Film, None),
            false,
        ),
    ]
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
        // Bindings 7..=21 keep their numbers so downstream shaders need not shift.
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
                (21, uniform),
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
        let meter_hdr = (
            ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE,
            sampled.1,
        );
        let meter_cam = (
            ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE,
            uniform.1,
        );
        let film_depth = (
            ShaderStages::VERTEX_FRAGMENT | ShaderStages::COMPUTE,
            depth.1,
        );
        let film = layout(
            d,
            "Negative",
            &[
                meter_hdr, sampler, meter_cam, meter_cam, volume, film_depth, light, sampled,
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
        let air = layout_from(d, "View through haze", &[uniform, volume, depth], 3);
        let shade = layout(d, "Beam shadows", &[depth, comparison]);
        let hdr_write = (
            ShaderStages::COMPUTE,
            BindingType::StorageTexture {
                access: StorageTextureAccess::WriteOnly,
                format: HDR,
                view_dimension: TextureViewDimension::D2,
            },
        );
        let temporal = layout(
            d,
            "Temporal history",
            &[
                (ShaderStages::COMPUTE, uniform.1),
                (ShaderStages::COMPUTE, sampled.1),
                (ShaderStages::COMPUTE, sampled.1),
                (ShaderStages::COMPUTE, depth.1),
                (ShaderStages::COMPUTE, sampled.1),
                (ShaderStages::COMPUTE, sampler.1),
                hdr_write,
                hdr_write,
            ],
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
            || {
                rayon::join(
                    || Library::parse(GRADING_SOURCE),
                    || Library::parse(RESOLVE_SOURCE),
                )
            },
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
            town_paths: town_paths.clone(),
            film: film.clone(),
            meter_out: meter_out.clone(),
            mip: mip.clone(),
            air: air.clone(),
            shade: shade.clone(),
            remember: remember.clone(),
            temporal: temporal.clone(),
        });

        let has_refl = cfg.reflections > 0;
        let has_rt = cfg.rt_enabled && cfg.reflections >= 2;

        // Pre-compile shared startup vertex modules once in parallel so all
        // pipelines reusing `building`, `person`, `tulle`, or `screen` share them.
        [
            (Family::World, "building"),
            (Family::World, "person"),
            (Family::World, "personStride"),
            (Family::World, "tulle"),
            (Family::World, "townLifeVertex"),
            (Family::World, "townFxVertex"),
            (Family::World, "screen"),
            (Family::World, "sprites"),
            (Family::World, "castShadow"),
            (Family::World, "objectShadow"),
            (Family::World, "valleyShadow"),
            (Family::Grading, "screen"),
        ]
        .into_par_iter()
        .for_each(|(fam, vs)| {
            let _ = shared.vertex_module(fam, vs);
        });

        let mut fg_specs = Vec::with_capacity(48);
        let mut bg_specs = Vec::with_capacity(32);
        for (id, spec, foreground) in render_spec_catalog(has_refl, has_rt, cfg.ultra) {
            if foreground {
                fg_specs.push((id, spec));
            } else {
                bg_specs.push((id, spec));
            }
        }

        const VERTEX_ATTRS: [VertexAttribute; 5] =
            vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2,3=>Float32x4,4=>Float32x4];
        const INSTANCE_ATTRS: [VertexAttribute; 7] = vertex_attr_array![5=>Float32x4,6=>Float32x4,7=>Float32x4,8=>Float32x4,9=>Float32x4,10=>Float32x4,11=>Float32x4];
        let buildings = [
            Some(VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: VertexStepMode::Vertex,
                attributes: &VERTEX_ATTRS,
            }),
            Some(VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: VertexStepMode::Instance,
                attributes: &INSTANCE_ATTRS,
            }),
        ];

        let silhouettes = |vs: &'static str,
                           vertices: VertexKind,
                           local: bool,
                           depth_format: TextureFormat| {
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

        let build_room_depth_solid = || {
            let walls = [Some(&common), Some(&glass)];
            let layout = d.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("roomDepthSolid"),
                bind_group_layouts: &walls,
                immediate_size: 0,
            });
            let vs_mod = shared.vertex_module(Family::World, "building");
            d.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("roomDepthSolid"),
                layout: Some(&layout),
                vertex: VertexState {
                    module: &vs_mod,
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
                cache: cache.as_ref().map(|c| &c.cache),
            })
        };

        let scope = d.push_error_scope(ErrorFilter::Validation);
        let (
            fg_built,
            ((cast_shadow, object_shadow), (valley_shadow, (room_depth_solid, (meter, settle)))),
        ) = rayon::join(
            || {
                fg_specs
                    .into_par_iter()
                    .map(|(id, spec)| (id, shared.build(spec)))
                    .collect::<Vec<_>>()
            },
            || {
                rayon::join(
                    || {
                        rayon::join(
                            || silhouettes("castShadow", VertexKind::Actors, true, DEPTH),
                            || silhouettes("objectShadow", VertexKind::Buildings, true, DEPTH),
                        )
                    },
                    || {
                        rayon::join(
                            || {
                                silhouettes(
                                    "valleyShadow",
                                    VertexKind::Buildings,
                                    false,
                                    VALLEY_DEPTH,
                                )
                            },
                            || {
                                rayon::join(build_room_depth_solid, || {
                                    rayon::join(
                                        || shared.compute_meter(),
                                        || shared.compute_settle(),
                                    )
                                })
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

        let mut direct: [Option<RenderPipeline>; RENDER_SPEC_COUNT] = std::array::from_fn(|_| None);
        for (id, pipe) in fg_built {
            direct[id] = Some(pipe);
        }

        let mut ready: [Option<ReadyPipeline>; RENDER_SPEC_COUNT] = std::array::from_fn(|_| None);
        let mut warmup_jobs = Vec::with_capacity(bg_specs.len());
        for (id, spec) in bg_specs {
            let shared_bg = Arc::clone(&shared);
            let rp = ReadyPipeline::deferred(move || shared_bg.build(spec));
            warmup_jobs.push(Arc::clone(&rp.0));
            ready[id] = Some(rp);
        }

        let room_depth = direct[ROOM_DEPTH].take().expect("foreground pipeline");
        let skin_depth = direct[SKIN_DEPTH].take().expect("foreground pipeline");
        let skin_depth_clipped = direct[SKIN_DEPTH_CLIPPED]
            .take()
            .expect("foreground pipeline");
        let skin_stride = direct[SKIN_STRIDE].take().expect("foreground pipeline");
        let skin_stride_solid = direct[SKIN_STRIDE_SOLID]
            .take()
            .expect("foreground pipeline");
        let skin_stride_core = direct[SKIN_STRIDE_CORE]
            .take()
            .expect("foreground pipeline");
        let still = direct[STILL].take().expect("foreground pipeline");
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
            quay: [take_ready(QUAY_0), take_ready(QUAY_1)],
            covered: [take_ready(COVERED_0), take_ready(COVERED_1)],
            core_floor: [take_ready(CORE_FLOOR_0), take_ready(CORE_FLOOR_1)],
            core_arch: [take_ready(CORE_ARCH_0), take_ready(CORE_ARCH_1)],
            core_carpet: [take_ready(CORE_CARPET_0), take_ready(CORE_CARPET_1)],
            core_wall: [take_ready(CORE_WALL_0), take_ready(CORE_WALL_1)],
            room_depth,
            room_depth_solid,
            skin_depth,
            skin_depth_clipped,
            skin_stride,
            skin_stride_core,
            skin_stride_solid,
            still,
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
            skin_solid: [take_ready(SKIN_SOLID_0), take_ready(SKIN_SOLID_1)],
            wisps: [take_ready(WISPS_0), take_ready(WISPS_1)],
            tulle: [take_ready(TULLE_0), take_ready(TULLE_1)],
            alpha: [take_ready(ALPHA_0), take_ready(ALPHA_1)],
            core_alpha: [take_ready(CORE_ALPHA_0), take_ready(CORE_ALPHA_1)],
            optical_alpha: [take_ready(OPTICAL_ALPHA_0), take_ready(OPTICAL_ALPHA_1)],
            shadow_decal: take_ready(SHADOW_DECAL),
            pane_alpha: [take_ready(PANE_ALPHA_0), take_ready(PANE_ALPHA_1)],
            crystal_alpha: take_ready(CRYSTAL_ALPHA),
            tableware_alpha: [take_ready(TABLEWARE_ALPHA_0), take_ready(TABLEWARE_ALPHA_1)],
            water_alpha: [take_ready(WATER_ALPHA_0), take_ready(WATER_ALPHA_1)],
            flame_alpha: take_ready(FLAME_ALPHA),
            scorch_alpha: take_ready(SCORCH_ALPHA),
            fire_smoke_alpha: take_ready(FIRE_SMOKE_ALPHA),
            surface_fire_alpha: take_ready(SURFACE_FIRE_ALPHA),
            spillway: take_ready(SPILLWAY),
            town_paths,
            town_life: take_ready(TOWN_LIFE),
            town_life_fx: take_ready(TOWN_LIFE_FX),
            town_life_glow: take_ready(TOWN_LIFE_GLOW),
            sky,
            particles,
            grains: take_ready(GRAINS),
            optical,
            diffuse_glow,
            diffuse_halo,
            mip,
            downsample,
            starburst: take_ready(STARBURST),
            meter_out,
            meter,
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
            anamorphic: [
                take_ready(ALFA_SPARK),
                take_ready(ALFA_STREAK),
                take_ready(ALFA_REDUCE),
                take_ready(ALFA_VEIL),
                take_ready(ALFA_STRAY),
                take_ready(ALFA_PREFILTER),
                take_ready(ALFA_GATHER),
                take_ready(ALFA_COMPOSE),
            ],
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
    use wgpu::naga;

    fn validate_wgsl(label: &str, wgsl: &str, expected_stage: naga::ShaderStage, entry: &str) {
        let module = naga::front::wgsl::parse_str(wgsl).unwrap_or_else(|e| {
            panic!(
                "naga WGSL parse failed for {label}:\n{}",
                e.emit_to_string(wgsl)
            )
        });
        assert_eq!(
            module.entry_points.len(),
            1,
            "{label} should contain exactly 1 entry point, got {}",
            module.entry_points.len()
        );
        assert_eq!(
            module.entry_points[0].stage, expected_stage,
            "{label} stage mismatch"
        );
        assert_eq!(
            module.entry_points[0].name, entry,
            "{label} entry name mismatch"
        );
        assert!(
            module.overrides.is_empty(),
            "{label} should have zero pipeline overrides"
        );
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        validator
            .validate(&module)
            .unwrap_or_else(|e| panic!("naga validation failed for {label}: {e:?}"));
    }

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
    fn all_pipeline_specs_prune_and_validate_with_naga() {
        let world_src = world_source();
        let world = Library::parse(&world_src);
        let grading = Library::parse(GRADING_SOURCE);
        let resolve = Library::parse(RESOLVE_SOURCE);
        let lib_for = |family| match family {
            Family::World => &world,
            Family::Grading => &grading,
        };

        let catalog = render_spec_catalog(true, true, true);
        assert_eq!(catalog.len(), RENDER_SPEC_COUNT);

        let mut seen_vs = std::collections::HashSet::new();
        for (id, spec, _) in catalog {
            let lib = lib_for(spec.family);
            if seen_vs.insert((spec.family as u8, spec.vs)) {
                let vs_wgsl = emit_vertex(lib, spec.vs);
                validate_wgsl(
                    &format!("VS {} (id {id})", spec.vs),
                    &vs_wgsl,
                    naga::ShaderStage::Vertex,
                    spec.vs,
                );
            }
            let fs_wgsl = emit_fragment(lib, spec);
            validate_wgsl(
                &format!(
                    "FS {} (id {id}, lamps={}, core={})",
                    spec.fs, spec.lamps, spec.core
                ),
                &fs_wgsl,
                naga::ShaderStage::Fragment,
                spec.fs,
            );
        }

        // Depth-only shadow and prepass vertex shaders.
        for vs in ["castShadow", "objectShadow", "valleyShadow", "building"] {
            let vs_wgsl = emit_vertex(&world, vs);
            validate_wgsl(
                &format!("depth VS {vs}"),
                &vs_wgsl,
                naga::ShaderStage::Vertex,
                vs,
            );
        }

        // Compute light meter and temporal resolve pipelines.
        let cs_wgsl = emit_compute(&grading, "meter");
        validate_wgsl("CS meter", &cs_wgsl, naga::ShaderStage::Compute, "meter");
        let settle_wgsl = emit_compute(&resolve, "settle");
        validate_wgsl(
            "CS settle",
            &settle_wgsl,
            naga::ShaderStage::Compute,
            "settle",
        );
    }

    #[test]
    fn world_shader_pruning_strips_unreachable_families() {
        let src = world_source();
        let lib = Library::parse(&src);

        let core_wall = emit_world_fragment(&lib, "coreWallPixel", false, true);
        assert!(
            core_wall.len() < src.len() / 3,
            "coreWallPixel should drop two thirds of the monolithic WGSL ({} vs {})",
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
        assert!(!core_wall.contains("fn townLifePixel("));
        assert!(!core_wall.contains("fn car_paint_radiance("));
        assert!(!core_wall.contains("fn clear_surface("));
        assert!(!core_wall.contains("fn water_surface("));
        assert!(!core_wall.contains("fn axminster_carpet("));

        let core_arch = emit_world_fragment(&lib, "coreArchPixel", false, true);
        assert!(core_arch.contains("fn interior("));
        assert!(!core_arch.contains("fn axminster_carpet("));
        assert!(!core_arch.contains("fn velvet_drapery("));
        assert!(!core_arch.contains("fn garden_surface("));
        assert!(!core_arch.contains("fn fitting_crystal("));
        assert!(!core_arch.contains("fn marble_floor("));

        let core_floor = emit_world_fragment(&lib, "coreFloorPixel", false, true);
        assert!(core_floor.contains("fn marble_floor("));
        assert!(!core_floor.contains("fn interior("));
        assert!(!core_floor.contains("fn axminster_carpet("));
        assert!(!core_floor.contains("fn garden_surface("));

        let core_carpet = emit_world_fragment(&lib, "coreCarpetPixel", false, true);
        assert!(core_carpet.contains("fn axminster_carpet("));
        assert!(!core_carpet.contains("fn marble_floor("));
        assert!(!core_carpet.contains("fn velvet_drapery("));
        assert!(!core_carpet.contains("fn garden_surface("));
        assert!(!core_carpet.contains("fn scenery_finish("));
        assert!(!core_carpet.contains("fn surface_tint("));
        assert!(!core_carpet.contains("fn handled("));

        let solid_cloth = emit_world_fragment(&lib, "solidClothPixel", false, true);
        assert!(!solid_cloth.contains("fn hair_lobes("));
        assert!(!solid_cloth.contains("fn hair_light("));
        assert!(!solid_cloth.contains("discard;"));

        let shadow_decal = emit_world_fragment(&lib, "shadowDecalPixel", false, true);
        assert!(!shadow_decal.contains("fn radiance("));
        assert!(!shadow_decal.contains("fn incident("));
        assert!(
            shadow_decal.len() < 18000,
            "shadowDecalPixel too large: {}",
            shadow_decal.len()
        );

        let pane_alpha = emit_world_fragment(&lib, "paneAlphaPixel", false, true);
        assert!(pane_alpha.contains("fn window_rain_glass("));
        assert!(!pane_alpha.contains("fn axminster_carpet("));
        assert!(!pane_alpha.contains("fn interior("));
        assert!(!pane_alpha.contains("fn fitting_crystal("));

        let crystal_alpha = emit_world_fragment(&lib, "crystalAlphaPixel", false, true);
        assert!(crystal_alpha.contains("fn fitting_crystal("));
        assert!(!crystal_alpha.contains("fn radiance("));
        assert!(!crystal_alpha.contains("fn incident("));
        assert!(!crystal_alpha.contains("fn interior("));

        let tableware = emit_world_fragment(&lib, "tablewarePixel", false, true);
        assert!(tableware.contains("fn crystal_surface("));
        assert!(!tableware.contains("fn water_surface("));
        assert!(!tableware.contains("fn worked_surface("));

        let water = emit_world_fragment(&lib, "waterPixel", false, true);
        assert!(water.contains("fn curtain_surface("));
        assert!(!water.contains("fn crystal_surface("));
        assert!(!water.contains("fn roomFinish("));

        for (name, max_bytes) in [
            ("flameAlphaPixel", 22000usize),
            ("scorchAlphaPixel", 18000usize),
            ("fireSmokePixel", 24000usize),
            ("surfaceFirePixel", 24000usize),
        ] {
            let emitted = emit_world_fragment(&lib, name, false, true);
            assert!(!emitted.contains("fn radiance("), "{name} pulled radiance");
            assert!(
                !emitted.contains("fn roomRadiance("),
                "{name} pulled roomRadiance"
            );
            assert!(!emitted.contains("fn glaze("), "{name} pulled glaze");
            assert!(!emitted.contains("fn interior("), "{name} pulled interior");
            assert!(
                emitted.len() < max_bytes,
                "{name} too large: {} (limit {max_bytes})",
                emitted.len()
            );
        }

        let covered = emit_world_fragment(&lib, "coveredPixel", false, false);
        assert!(!covered.contains("fn vista_light("));
        assert!(!covered.contains("fn march_flame("));
        assert!(!covered.contains("fn march_flame_ex("));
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

        let tulle = emit_world_fragment(&lib, "tullePixel", false, true);
        assert!(!tulle.contains("fn skin_gloss("));
        assert!(!tulle.contains("fn hair_lobes("));
        assert!(!tulle.contains("fn worked_surface("));

        let town_life = emit_world_fragment(&lib, "townLifePixel", false, false);
        assert!(
            town_life.len() < src.len() / 5,
            "townLifePixel should drop >80% of monolithic WGSL ({} vs {})",
            town_life.len(),
            src.len()
        );

        let depth = emit_world_fragment(&lib, "roomDepth", false, false);
        assert!(depth.len() < 8000, "roomDepth too large: {}", depth.len());
    }
}
