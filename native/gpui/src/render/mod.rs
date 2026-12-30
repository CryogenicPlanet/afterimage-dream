//! Portable wgpu renderer. A live surface and offscreen capture use exactly
//! the same passes. Only image presentation and QA perform CPU readback.
mod diffraction;
mod pipeline;
mod texture;
mod volume;
use crate::{
    data::{Resources, xz},
    geometry::{self, Batch, Mesh, Shape},
    stage::{LightPoint, View},
    wardrobe::{CAST, PALETTE, Wardrobe, model_id},
};
use anyhow::{Context, Result, bail, ensure};
use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use glam::{Mat4, Vec4};
use pipeline::{Pipelines, group};
use std::{collections::BTreeMap, ops::Range, time::Instant};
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
    focus: [f32; 4],
    scene: [f32; 4],
    clip: Vec4,
    silver: Vec4,
    fabric: [f32; 4],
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

struct Model {
    samples: gpu::Buffer,
    surface: Vec<crate::wardrobe::SkinVertex>,
    vertices: gpu::Buffer,
    indices: gpu::Buffer,
    parts: Vec<(Range<u32>, gpu::BindGroup)>,
}
struct Geometry {
    v: gpu::Buffer,
    i: gpu::Buffer,
    n: u32,
}
impl Geometry {
    fn new(d: &gpu::Device, key: Shape, batch: &Batch) -> Self {
        let mesh = Mesh::make(key, batch);
        assert!(!mesh.indices.is_empty(), "{key:?} has no geometry");
        Self {
            v: init(d, "Geometry", Use::VERTEX, cast_slice(&mesh.vertices)),
            i: init(d, "Elements", Use::INDEX, cast_slice(&mesh.indices)),
            n: mesh.indices.len() as u32,
        }
    }
}

#[derive(Default)]
struct Instances {
    buffer: Option<gpu::Buffer>,
    draws: Vec<(Shape, Range<u32>)>,
    alpha_start: usize,
}
impl Instances {
    fn upload(
        &mut self,
        d: &gpu::Device,
        q: &gpu::Queue,
        meshes: &mut BTreeMap<Shape, Geometry>,
        batch: &Batch,
    ) {
        let mut instances = Vec::new();
        self.draws.clear();
        self.alpha_start = batch.opaque.len();
        for (&key, list) in batch.opaque.iter().chain(&batch.alpha) {
            meshes
                .entry(key)
                .or_insert_with(|| Geometry::new(d, key, batch));
            let start = instances.len() as u32;
            instances.extend_from_slice(list);
            self.draws.push((key, start..instances.len() as u32));
        }
        if instances.is_empty() {
            return;
        }
        let data = cast_slice(&instances);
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
        alpha: bool,
        shadows: bool,
    ) {
        let calls = if alpha {
            &self.draws[self.alpha_start..]
        } else {
            &self.draws[..self.alpha_start]
        };
        if calls.is_empty() {
            return;
        }
        r.set_vertex_buffer(1, self.buffer.as_ref().unwrap().slice(..));
        for (key, range) in calls {
            // Keep architectural roofs and chandeliers out of the direct light.
            if shadows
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
                            | "stand",
                        ..
                    )
                )
            {
                continue;
            }
            let m = &meshes[key];
            r.set_vertex_buffer(0, m.v.slice(..));
            r.set_index_buffer(m.i.slice(..), gpu::IndexFormat::Uint32);
            r.draw_indexed(0..m.n, 0, range.clone());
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
        .filter_map(|row| {
            let m = row.transform;
            let pivot = m.transform_point3(glam::vec3(0., 1.19, 0.));
            let clip = vp * pivot.extend(1.);
            if clip.w < -1.4 || clip.x.abs() > clip.w + 1.4 || clip.y.abs() > clip.w + 2.15 {
                return None;
            }
            let n = m
                .transform_vector3(glam::vec3(0., 0.053f32.sin(), 0.053f32.cos()))
                .normalize();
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

struct Targets {
    w: u32,
    h: u32,
    hdr: gpu::TextureView,
    reflection: [gpu::TextureView; 2],
    reflection_depth: gpu::TextureView,
    glass: gpu::BindGroup,
    blank: gpu::BindGroup,
    depth: gpu::TextureView,
    output: gpu::Texture,
    post: gpu::BindGroup,
    optical: [gpu::BindGroup; 2],
    diffusion: [gpu::TextureView; 3],
    staging: gpu::Buffer,
    stride: u32,
}
impl Targets {
    fn new(
        d: &gpu::Device,
        p: &Pipelines,
        w: u32,
        h: u32,
        lenses: [&gpu::Buffer; 2],
        field: &gpu::Texture,
        format: gpu::TextureFormat,
    ) -> Self {
        let hdr =
            target(d, w, h, pipeline::HDR, Tex::TEXTURE_BINDING).create_view(&Default::default());
        let depth =
            target(d, w, h, pipeline::DEPTH, Tex::TEXTURE_BINDING).create_view(&Default::default());
        let output = target(d, w, h, format, Tex::COPY_SRC);
        let stride = (w * 4).next_multiple_of(gpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let staging = d.create_buffer(&gpu::BufferDescriptor {
            label: Some("Capture"),
            size: (stride * h) as u64,
            usage: Use::MAP_READ | Use::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = d.create_sampler(&gpu::SamplerDescriptor {
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            ..Default::default()
        });
        let (rw, rh) = ((w / 2).max(1), (h / 2).max(1));
        let reflection = std::array::from_fn(|_| {
            target(d, rw, rh, pipeline::HDR, Tex::TEXTURE_BINDING).create_view(&Default::default())
        });
        let reflection_depth =
            target(d, rw, rh, pipeline::DEPTH, Tex::empty()).create_view(&Default::default());
        let glass = pipeline::group_from(
            d,
            &p.glass,
            &[TV(&reflection[0]), TV(&reflection[1]), S(&sampler)],
            3,
        );
        let fallback =
            target(d, 1, 1, pipeline::HDR, Tex::TEXTURE_BINDING).create_view(&Default::default());
        let blank =
            pipeline::group_from(d, &p.glass, &[TV(&fallback), TV(&fallback), S(&sampler)], 3);
        let diffusion = [4, 16, 2].map(|scale| {
            target(
                d,
                (w / scale).max(1),
                (h / scale).max(1),
                pipeline::HDR,
                Tex::TEXTURE_BINDING,
            )
            .create_view(&Default::default())
        });
        let field = field.create_view(&Default::default());
        let lens = |source: &gpu::TextureView,
                    a: &gpu::TextureView,
                    b: &gpu::TextureView,
                    c: &gpu::TextureView| {
            group(
                d,
                &p.film,
                &[
                    TV(source),
                    S(&sampler),
                    lenses[0].as_entire_binding(),
                    lenses[1].as_entire_binding(),
                    TV(&field),
                    TV(&depth),
                    TV(a),
                    TV(b),
                    TV(c),
                ],
            )
        };
        let optical = [
            lens(&hdr, &hdr, &hdr, &hdr),
            lens(&diffusion[0], &hdr, &hdr, &hdr),
        ];
        let post = lens(&hdr, &diffusion[0], &diffusion[1], &diffusion[2]);
        Self {
            w,
            h,
            hdr,
            reflection,
            reflection_depth,
            glass,
            blank,
            depth,
            output,
            post,
            optical,
            diffusion,
            staging,
            stride,
        }
    }
}

pub struct Renderer {
    device: gpu::Device,
    queue: gpu::Queue,
    adapter: gpu::Adapter,
    format: gpu::TextureFormat,
    basin: gpu::Texture,
    fields: [gpu::Texture; 2],
    pipelines: Pipelines,
    light_depth: gpu::TextureView,
    depth_bindings: gpu::BindGroup,
    common: [gpu::BindGroup; 3],
    frame: [gpu::Buffer; 3],
    skin: gpu::Buffer,
    exposure: gpu::Buffer,
    targets: Targets,
    meshes: BTreeMap<Shape, Geometry>,
    room: Instances,
    foreground: Instances,
    revision: Option<u64>,
    wardrobe: Wardrobe,
    cast: Vec<Model>,
    lights: gpu::Buffer,
    light_spans: [std::ops::Range<u32>; 3],
    echoes: crate::effects::Echoes,
    sparks: gpu::Buffer,
    pub description: String,
}
impl Renderer {
    pub fn new(
        res: &Resources,
        instance: &gpu::Instance,
        surface: Option<&gpu::Surface>,
        w: u32,
        h: u32,
    ) -> Result<Self> {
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
        let (d, q) = pollster::block_on(adapter.request_device(&gpu::DeviceDescriptor {
            label: Some("After the Vows"),
            ..Default::default()
        }))?;
        let sky = skydome(&d, &q);
        let wardrobe = Wardrobe::load(&res.wardrobe)?;
        let pipelines = Pipelines::new(&d, format);
        let maps = texture::maps(&d, &q, res, &wardrobe)?;
        let frame =
            std::array::from_fn(|_| storage(&d, "Camera", Use::UNIFORM, size_of::<Frame>() as u64));
        let skin = storage(
            &d,
            "Pose palette",
            Use::STORAGE,
            (CAST * PALETTE * size_of::<Mat4>()) as u64,
        );
        let exposure = storage(&d, "Exposure", Use::UNIFORM, 16);
        let sampler = d.create_sampler(&gpu::SamplerDescriptor {
            address_mode_u: gpu::AddressMode::Repeat,
            address_mode_v: gpu::AddressMode::Repeat,
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            mipmap_filter: gpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        let signs = texture::signs(&d, &q)?;
        let n = crate::basin::N as u32;
        let basin = target(
            &d,
            n,
            n * 3,
            gpu::TextureFormat::Rgba8Unorm,
            Tex::TEXTURE_BINDING | Tex::COPY_DST,
        );
        let basin_view = basin.create_view(&Default::default());
        let light_depth = target(&d, 3072, 2304, pipeline::DEPTH, Tex::TEXTURE_BINDING)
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
            &[frame[2].as_entire_binding(), skin.as_entire_binding()],
        );
        let fields = [volume::texture(&d), volume::texture(&d)];
        let field_views = fields
            .each_ref()
            .map(|f| f.create_view(&Default::default()));
        let album = texture::album(&d, &q)?;
        let common = frame.each_ref().map(|frame| {
            group(
                &d,
                &pipelines.common,
                &[
                    frame.as_entire_binding(),
                    skin.as_entire_binding(),
                    S(&sampler),
                    TV(&maps["maker_marble_albedo.png"]),
                    TV(&maps["maker_marble_normal.png"]),
                    TV(&maps["maker_stone_wall_albedo.png"]),
                    TV(&maps["maker_stone_wall_normal.png"]),
                    TV(&maps["deck_diff.jpg"]),
                    TV(&maps["deck_nor_gl.jpg"]),
                    TV(&signs),
                    TV(&light_depth),
                    S(&shadow_filter),
                    TV(&basin_view),
                    TV(&album),
                    TV(&field_views[0]),
                    TV(&field_views[1]),
                    TV(&sky),
                ],
            )
        });
        let mut cast = vec![];
        for (id, a) in wardrobe.actors().iter().enumerate() {
            let (mut v, mut i) = a.mesh(&res.wardrobe)?;
            let mut sections = a.parts.clone();
            crate::wardrobe::satin::fit(&mut v, &mut i, &mut sections)?;
            let mut first = 0u32;
            let mut parts = vec![];
            for p in &sections {
                let geometry::Paint(mut tint, params) = texture::fabric(p, id);
                tint[3] = a.height;
                let material = init(&d, "Fabric", Use::UNIFORM, cast_slice(&[tint, params]));
                let albedo = if p.kind == "bridal" { "" } else { &p.albedo };
                let normal = p.normal.as_deref().unwrap_or("flat");
                let binding = group(
                    &d,
                    &pipelines.cloth,
                    &[
                        TV(&maps[albedo]),
                        TV(&maps[normal]),
                        material.as_entire_binding(),
                    ],
                );
                let end = first + p.indices as u32;
                parts.push((first..end, binding));
                first = end;
            }
            let cloud = diffraction::cloud(&v, &i, &sections);
            ensure!(!cloud.is_empty(), "No surface on {}", a.file);
            cast.push(Model {
                samples: init(&d, "Silver grains", Use::VERTEX, cast_slice(&cloud)),
                surface: cloud[..256].to_vec(),
                vertices: init(&d, &a.file, Use::VERTEX, cast_slice(&v)),
                indices: init(&d, "Skin elements", Use::INDEX, cast_slice(&i)),
                parts,
            });
        }
        let targets = Targets::new(
            &d,
            &pipelines,
            w,
            h,
            [&exposure, &frame[2]],
            &fields[0],
            format,
        );
        let mut field = crate::effects::field();
        let hotel = field.len() as u32;
        crate::effects::spectrum(&mut field, false);
        let terminal = field.len() as u32;
        crate::effects::spectrum(&mut field, true);
        let light_spans = [0..hotel, hotel..terminal, terminal..field.len() as u32];
        let lights = init(&d, "Prism", Use::VERTEX, cast_slice(&field));
        let sparks = storage(
            &d,
            "Afterglow",
            Use::VERTEX,
            (98304 * size_of::<LightPoint>()) as u64,
        );
        eprintln!(
            "{description}, {w}x{h}, {} meshes, {} texture maps, ready in {:.2}s",
            cast.len(),
            maps.len(),
            start.elapsed().as_secs_f32()
        );
        Ok(Self {
            device: d,
            queue: q,
            adapter,
            format,
            basin,
            fields,
            pipelines,
            light_depth,
            depth_bindings,
            common,
            frame,
            skin,
            exposure,
            targets,
            meshes: BTreeMap::new(),
            room: Instances::default(),
            foreground: Instances::default(),
            revision: None,
            wardrobe,
            cast,
            lights,
            light_spans,
            echoes: Default::default(),
            sparks,
            description,
        })
    }
    pub fn resize(&mut self, w: u32, h: u32, surface: Option<&gpu::Surface>) -> Result<()> {
        if self.targets.w != w || self.targets.h != h {
            self.targets = Targets::new(
                &self.device,
                &self.pipelines,
                w,
                h,
                [&self.exposure, &self.frame[2]],
                &self.fields[0],
                self.format,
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
    pub fn present(&mut self, view: View, s: &gpu::Surface) -> Result<bool> {
        let image = match s.get_current_texture() {
            gpu::CurrentSurfaceTexture::Success(i) | gpu::CurrentSurfaceTexture::Suboptimal(i) => i,
            gpu::CurrentSurfaceTexture::Lost | gpu::CurrentSurfaceTexture::Outdated => {
                self.resize(self.targets.w, self.targets.h, Some(s))?;
                return Ok(false);
            }
            gpu::CurrentSurfaceTexture::Timeout | gpu::CurrentSurfaceTexture::Occluded => {
                return Ok(false);
            }
            gpu::CurrentSurfaceTexture::Validation => bail!("Failed to acquire display surface"),
        };
        let target = image.texture.create_view(&Default::default());
        self.render(view, &target, false)?;
        self.queue.present(image);
        Ok(true)
    }

    pub fn offscreen(&mut self, view: View) -> Result<()> {
        let output = self.targets.output.create_view(&Default::default());
        self.render(view, &output, false)?;
        self.device.poll(gpu::PollType::wait_indefinitely())?;
        Ok(())
    }
    pub fn readback(&mut self, view: View, bgra: bool) -> Result<image::RgbaImage> {
        let output = self.targets.output.create_view(&Default::default());
        self.render(view, &output, true)?;
        let t = &self.targets;
        let slice = t.staging.slice(..);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        slice.map_async(gpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(gpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        let data = slice.get_mapped_range()?;
        let mut bytes = Vec::with_capacity((t.w * t.h * 4) as usize);
        for row in data.chunks_exact(t.stride as usize) {
            bytes.extend_from_slice(&row[..t.w as usize * 4]);
        }
        drop(data);
        t.staging.unmap();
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

    fn render(&mut self, mut v: View, output: &gpu::TextureView, read: bool) -> Result<()> {
        let t = &self.targets;
        let d = &self.device;
        let q = &self.queue;
        let vp = Mat4::from_scale(glam::vec3(v.zoom, v.zoom, 1.)) * v.camera.matrix(t.w, t.h);
        let eye = xz(v.camera.p, v.camera.eye);
        if let Some(normal_map) = v.basin {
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
        let plane = looking_glass(v.room, eye, vp, v.preferred_mirror);
        let flags = Frame {
            scene: [
                v.depth as u32 as f32,
                if v.lamp && !v.dark { 1. } else { 0. },
                0.,
                v.transition,
            ],
            clip: Vec4::W,
            silver: plane.unwrap_or(Vec4::W),
            // Use the captured cast for prints as well as the live camera.
            fabric: [
                v.cast[0]
                    .hem_since
                    .map_or(0., |t| ((v.time - t) / 0.41).clamp(0., 1.)),
                0.,
                0.,
                0.,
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
        let mut views = [flags.reflected(Vec4::Y, 1., t.w / 2, t.h / 2), flags, flags];
        if let Some(p) = plane {
            views[1] = flags.reflected(p, 2., t.w / 2, t.h / 2);
        }
        for (i, frame) in views.iter().enumerate() {
            q.write_buffer(&self.frame[i], 0, bytes_of(frame));
        }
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
                0.,
            ]),
        );
        let mut palette = [[Mat4::IDENTITY; PALETTE]; CAST];
        let mut visible = Vec::with_capacity(CAST);
        if self.revision != Some(v.revision) {
            // Samples were gathered against the old world and cast.
            self.echoes = Default::default();
        }
        self.echoes.begin(v.time);
        for (id, bones) in palette.iter_mut().enumerate() {
            if !v.present[id] {
                continue;
            }
            let m = v.cast[id];
            let in_frame = views.iter().any(|view| {
                let clip = view.vp * xz(m.pos, 1.).extend(1.);
                clip.w >= -1.8 && clip.x.abs() <= clip.w + 2.7 && clip.y.abs() <= clip.w + 2.7
            });
            if !in_frame {
                continue;
            }
            let pose = self.wardrobe.sample(id, &m, v.time, v.show);
            *bones = pose.bones;
            v.accessorize(id, &pose);
            self.echoes
                .actor(id, &mut v, &pose, &self.cast[model_id(id)].surface);
            visible.push(id);
        }
        self.echoes.finish(&mut v);
        q.write_buffer(&self.skin, 0, cast_slice(&palette));
        if self.revision != Some(v.revision) {
            self.meshes.retain(|k, _| {
                // Craft slots are local to this revision of the scene.
                if matches!(k, Shape::Craft(..)) {
                    return false;
                }
                !matches!(k, Shape::Recipe(..))
                    || v.room.opaque.contains_key(k)
                    || v.room.alpha.contains_key(k)
            });
            volume::bake(q, &self.fields, v.venue);
            self.room.upload(d, q, &mut self.meshes, v.room);
            self.revision = Some(v.revision);
        }
        self.foreground
            .upload(d, q, &mut self.meshes, &v.foreground);
        ensure!(v.points.len() <= 98304, "Particle budget exceeded");
        if !v.points.is_empty() {
            q.write_buffer(&self.sparks, 0, cast_slice(&v.points));
        }
        let mut cmd = d.create_command_encoder(&gpu::CommandEncoderDescriptor {
            label: Some("Hotel"),
        });
        {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Shadow silhouettes"),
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
            r.set_pipeline(&self.pipelines.object_shadow);
            r.set_bind_group(0, &self.depth_bindings, &[]);
            self.room.draw(&mut r, &self.meshes, false, true);
            self.foreground.draw(&mut r, &self.meshes, false, false);
            r.set_pipeline(&self.pipelines.cast_shadow);
            for &id in &visible {
                let model = &self.cast[model_id(id)];
                r.set_vertex_buffer(0, model.vertices.slice(..));
                r.set_index_buffer(model.indices.slice(..), gpu::IndexFormat::Uint16);
                let count = model.parts.last().unwrap().0.end;
                r.draw_indexed(0..count, 0, id as u32..id as u32 + 1);
            }
        }
        for pass in 0..3 {
            if pass == 1 && plane.is_none() {
                continue;
            }
            let reflecting = pass < 2;
            let colour = if reflecting {
                &t.reflection[pass]
            } else {
                &t.hdr
            };
            let glass = if reflecting { &t.blank } else { &t.glass };
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some(["Polished stone", "Looking glass", "Stage"][pass]),
                color_attachments: &[attachment(colour)],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: if reflecting {
                        &t.reflection_depth
                    } else {
                        &t.depth
                    },
                    depth_ops: Some(gpu::Operations {
                        load: gpu::LoadOp::Clear(1.),
                        store: if reflecting {
                            gpu::StoreOp::Discard
                        } else {
                            gpu::StoreOp::Store
                        },
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            r.set_pipeline(&self.pipelines.sky);
            r.set_bind_group(0, &self.common[pass], &[]);
            r.draw(0..3, 0..1);
            r.set_pipeline(&self.pipelines.opaque);
            r.set_bind_group(1, glass, &[]);
            self.room.draw(&mut r, &self.meshes, false, false);
            self.foreground.draw(&mut r, &self.meshes, false, false);
            r.set_pipeline(&self.pipelines.skin);
            for &id in &visible {
                let model = &self.cast[model_id(id)];
                r.set_vertex_buffer(0, model.vertices.slice(..));
                r.set_index_buffer(model.indices.slice(..), gpu::IndexFormat::Uint16);
                let i = id as u32;
                for (range, materials) in &model.parts {
                    r.set_bind_group(1, materials, &[]);
                    r.draw_indexed(range.clone(), 0, i..i + 1);
                }
            }
            r.set_pipeline(&self.pipelines.alpha);
            r.set_bind_group(1, glass, &[]);
            self.room.draw(&mut r, &self.meshes, true, false);
            self.foreground.draw(&mut r, &self.meshes, true, false);
            // No CPU copy of the current silhouette. Six vertices identify the
            // actor and every instance looks up that actor's current bone palette.
            if !v.dark {
                r.set_pipeline(&self.pipelines.grains);
                for &id in &visible {
                    let distance = v.cast[id].pos.distance(v.camera.p);
                    let scale = (4.0 * v.zoom / distance.max(1.)).min(1.);
                    let detail = if reflecting { 0.32 } else { 1. };
                    let count = (diffraction::N as f32 * detail * scale * scale) as u32;
                    if count < 256 {
                        continue;
                    }
                    let start = id as u32 * 6;
                    r.set_vertex_buffer(0, self.cast[model_id(id)].samples.slice(..));
                    r.draw(start..start + 6, 0..count);
                }
            }
            r.set_pipeline(&self.pipelines.particles);
            if !v.dark {
                r.set_vertex_buffer(0, self.lights.slice(..));
                r.draw(0..6, self.light_spans[v.depth as usize].clone());
            }
            if !v.points.is_empty() {
                r.set_vertex_buffer(0, self.sparks.slice(..));
                r.draw(0..6, 0..v.points.len() as u32);
            }
        }
        for (idx, dest) in t.diffusion.iter().enumerate() {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some(["Emulsion", "Halation", "Light shafts & contact"][idx]),
                color_attachments: &[attachment(dest)],
                ..Default::default()
            });
            r.set_pipeline(&self.pipelines.optical[idx]);
            r.set_bind_group(0, &t.optical[usize::from(idx == 1)], &[]);
            r.draw(0..3, 0..1);
        }
        {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Filmic finish"),
                color_attachments: &[attachment(output)],
                ..Default::default()
            });
            r.set_pipeline(&self.pipelines.post);
            r.set_bind_group(0, &t.post, &[]);
            r.draw(0..3, 0..1);
        }
        if read {
            cmd.copy_texture_to_buffer(
                t.output.as_image_copy(),
                gpu::TexelCopyBufferInfo {
                    buffer: &t.staging,
                    layout: gpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(t.stride),
                        rows_per_image: Some(t.h),
                    },
                },
                t.output.size(),
            );
        }
        q.submit([cmd.finish()]);
        Ok(())
    }
}

fn skydome(d: &gpu::Device, q: &gpu::Queue) -> gpu::TextureView {
    let sky =
        target(d, 4096, 1024, pipeline::HDR, Tex::TEXTURE_BINDING).create_view(&Default::default());
    let shader = d.create_shader_module(gpu::include_wgsl!("skylight.wgsl"));
    let p = d.create_render_pipeline(&gpu::RenderPipelineDescriptor {
        label: Some("Mountain light"),
        layout: None,
        vertex: gpu::VertexState {
            module: &shader,
            entry_point: Some("vault"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(gpu::FragmentState {
            module: &shader,
            entry_point: Some("expose"),
            targets: &[Some(gpu::ColorTargetState {
                format: pipeline::HDR,
                blend: None,
                write_mask: gpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        multiview_mask: None,
        cache: None,
    });
    let mut cmd = d.create_command_encoder(&Default::default());
    {
        let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
            label: Some("Alpenglow"),
            color_attachments: &[attachment(&sky)],
            ..Default::default()
        });
        r.set_pipeline(&p);
        r.draw(0..3, 0..1);
    }
    q.submit([cmd.finish()]);
    sky
}
