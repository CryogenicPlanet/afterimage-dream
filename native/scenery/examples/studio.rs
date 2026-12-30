//! Standalone prop inspection with the same portable geometry as the game.
use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use dream_scenery::{Asset, Detail, Part, Vertex, build};
use glam::{Mat4, Vec3, vec3};
use std::{env, fs::File, io::BufWriter, path::Path};
use wgpu::{self as w, util::DeviceExt};

const W: u32 = 1280;
const H: u32 = 960;
const SHADOW: u32 = 2048;
const FORMAT: w::TextureFormat = w::TextureFormat::Rgba8UnormSrgb;
const Z: w::TextureFormat = w::TextureFormat::Depth32Float;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Data {
    position: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    color: [f32; 4],
    finish: [f32; 4],
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Scene {
    camera: [f32; 16],
    sunlight: [f32; 16],
    eye: [f32; 4],
    light: [f32; 4],
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let seed = env::var("SCENE_SEED")
        .ok()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(6);
    pollster::block_on(async {
        let gpu = w::Instance::default()
            .request_adapter(&Default::default())
            .await
            .unwrap();
        let (device, queue) = gpu.request_device(&Default::default()).await.unwrap();
        println!("{}", gpu.get_info().name);
        let shader = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Studio"),
            source: w::ShaderSource::Wgsl(
                [
                    dream_scenery::MATERIALS,
                    dream_scenery::FIRE,
                    include_str!("studio.wgsl"),
                ]
                .join("\n")
                .into(),
            ),
        });
        let pipe = |depth_only: bool, transparent: bool| {
            device.create_render_pipeline(&w::RenderPipelineDescriptor{
            label:None,layout:None,
            vertex:w::VertexState{module:&shader,entry_point:Some(if depth_only{"shadow_vs"}else{"vs"}),buffers:&[
                Some(w::VertexBufferLayout{array_stride:size_of::<Data>() as u64,step_mode:w::VertexStepMode::Vertex,
                attributes:&w::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x2,3=>Float32x4,4=>Float32x4]})
            ],compilation_options:Default::default()},
            primitive:Default::default(),
            depth_stencil:Some(w::DepthStencilState{format:Z,depth_write_enabled:Some(!transparent),depth_compare:Some(w::CompareFunction::LessEqual),bias:if depth_only{w::DepthBiasState{constant:2,slope_scale:1.5,clamp:0.}}else{Default::default()},stencil:Default::default()}),
            multisample:w::MultisampleState{count:if depth_only{1}else{4},..Default::default()},
            fragment:(!depth_only).then_some(w::FragmentState{module:&shader,entry_point:Some("fs"),targets:&[Some(w::ColorTargetState{format:FORMAT,blend:transparent.then_some(w::BlendState::ALPHA_BLENDING),write_mask:w::ColorWrites::ALL})],compilation_options:Default::default()}),
            multiview_mask:None,cache:None,
        })
        };
        let shadow = pipe(true, false);
        let paint = pipe(false, false);
        let glass = pipe(false, true);
        let target = |format, samples, shadow| {
            device.create_texture(&w::TextureDescriptor {
                label: None,
                size: w::Extent3d {
                    width: if shadow { SHADOW } else { W },
                    height: if shadow { SHADOW } else { H },
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: w::TextureDimension::D2,
                format,
                usage: w::TextureUsages::RENDER_ATTACHMENT
                    | if shadow {
                        w::TextureUsages::TEXTURE_BINDING
                    } else if samples == 1 {
                        w::TextureUsages::COPY_SRC
                    } else {
                        w::TextureUsages::empty()
                    },
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let color = target(FORMAT, 1, false);
        let screen = color.create_view(&Default::default());
        let msaa = target(FORMAT, 4, false).create_view(&Default::default());
        let depth = target(Z, 4, false).create_view(&Default::default());
        let shade = target(Z, 1, true).create_view(&Default::default());
        let sampler = device.create_sampler(&w::SamplerDescriptor {
            compare: Some(w::CompareFunction::LessEqual),
            min_filter: w::FilterMode::Linear,
            mag_filter: w::FilterMode::Linear,
            ..Default::default()
        });
        let download = device.create_buffer(&w::BufferDescriptor {
            size: (W * H * 4) as u64,
            label: None,
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let upload = |props, data: &[u8]| {
            device.create_buffer_init(&w::util::BufferInitDescriptor {
                label: None,
                contents: data,
                usage: props,
            })
        };
        for name in args {
            let now = std::time::Instant::now();
            let gravity = env::var("SCENE_GRAVITY")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(1.);
            let detail = if env::var_os("SCENE_FAR").is_some() {
                Detail::Far
            } else {
                Detail::Near
            };
            let mut asset = if name == "flame" {
                let mut volume=dream_scenery::design::Design::parse(
                    r#"{"name":"flame","parts":[{"finish":"glass","at":[0,0.85,0],"form":{"kind":"box","size":[1.6,1.7,1.6]}}]}"#
                ).unwrap().generate(detail).unwrap();
                volume.parts[0].material = "burn sample".into();
                volume
            } else if name.ends_with(".json") {
                let source = std::fs::read_to_string(&name).unwrap();
                dream_scenery::design::Design::parse(&source)
                    .unwrap()
                    .generate(detail)
                    .unwrap()
            } else {
                build(&name, seed, gravity, detail).expect("unrecognized prop")
            };
            let name = Path::new(&name)
                .file_stem()
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned();
            let dt = now.elapsed();
            let mut high = Vec3::splat(-100.);
            let mut low = Vec3::splat(100.);
            for v in asset.parts.iter().flat_map(|p| &p.vertices) {
                let p = Vec3::from_array(v.position);
                low = low.min(p);
                high = high.max(p);
            }
            let size = high - low;
            let focus = (low + high) * 0.5;
            let span = (size.y + size.z.min(size.x) * 0.29).max(size.x.max(size.z) * 0.83);
            let mut eye = match name.as_str() {
                "car" => vec3(0.8, 0.42, 1.0),
                "door" | "waterfall" => vec3(0.4, 0.08, 1.3),
                "rug" | "runner" => vec3(0.11, 1.26, 0.73),
                "table" => vec3(0.4, 0.9, 1.4),
                "candelabra" => vec3(0.4, 0.09, 1.4),
                _ => vec3(0.82, 0.45, 1.28),
            };
            if let Ok(az) = env::var("SCENE_AZIMUTH") {
                eye = glam::Quat::from_rotation_y(az.parse::<f32>().unwrap().to_radians()) * eye;
            }
            let zoom = env::var("SCENE_ZOOM")
                .ok()
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(1.);
            let y = env::var("SCENE_Y")
                .ok()
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or(focus.y);
            let centre = |axis: &str, default: f32| {
                env::var(axis)
                    .ok()
                    .and_then(|a| a.parse().ok())
                    .unwrap_or(default)
            };
            let aim = vec3(centre("SCENE_X", focus.x), y, centre("SCENE_Z", focus.z));
            eye.y = centre("SCENE_ELEVATION", eye.y);
            eye = aim + eye.normalize() * span * 1.84 / zoom;
            let light = vec3(-0.51, 0.88, 0.61).normalize();
            let camera =
                Mat4::perspective_rh(40_f32.to_radians(), W as f32 / H as f32, 0.015, 140.)
                    * Mat4::look_at_rh(eye, aim, Vec3::Y);
            let shadow_cam = Mat4::orthographic_rh(-span, span, -span, span, 0.1, span * 6.)
                * Mat4::look_at_rh(focus + light * span * 3., focus, Vec3::Y);
            let scene = Scene {
                camera: camera.to_cols_array(),
                sunlight: shadow_cam.to_cols_array(),
                eye: eye.extend(span).to_array(),
                light: light
                    .extend(
                        env::var("SCENE_TIME")
                            .ok()
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(2.8),
                    )
                    .to_array(),
            };
            let uniform = upload(w::BufferUsages::UNIFORM, bytes_of(&scene));
            let bg = |pipeline: &w::RenderPipeline, n: usize| {
                device.create_bind_group(&w::BindGroupDescriptor {
                    label: None,
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &[
                        w::BindGroupEntry {
                            binding: 0,
                            resource: uniform.as_entire_binding(),
                        },
                        w::BindGroupEntry {
                            binding: 1,
                            resource: w::BindingResource::TextureView(&shade),
                        },
                        w::BindGroupEntry {
                            binding: 2,
                            resource: w::BindingResource::Sampler(&sampler),
                        },
                    ][..n],
                })
            };
            let light_group = bg(&shadow, 1);
            let group = bg(&paint, 3);
            let glass_group = bg(&glass, 3);
            floor(&mut asset);
            asset.parts.sort_by_key(|p| p.color[3] < 0.999);
            let mut verts = vec![];
            let mut ix = vec![];
            let mut solid = 0;
            for part in asset.parts {
                let offset = verts.len() as u32;
                let class = dream_scenery::material_id(&part.material);
                for Vertex {
                    position,
                    normal,
                    uv,
                } in part.vertices
                {
                    verts.push(Data {
                        position,
                        normal,
                        uv,
                        color: part.color,
                        finish: [part.roughness, part.metal, part.emission, class as f32],
                    });
                }
                ix.extend(part.indices.iter().map(|i| offset + i));
                if part.color[3] >= 0.999 {
                    solid = ix.len() as u32;
                }
            }
            println!(
                "{} {:?}   {} vertices  {} triangles   {:.2} x {:.2} x {:.2} m",
                name,
                dt,
                verts.len(),
                ix.len() / 3,
                size.x,
                size.y,
                size.z
            );
            let vb = upload(w::BufferUsages::VERTEX, cast_slice(&verts));
            let ib = upload(w::BufferUsages::INDEX, cast_slice(&ix));
            let mut encoder = device.create_command_encoder(&Default::default());
            for first in [true, false] {
                let targets = [Some(w::RenderPassColorAttachment {
                    view: &msaa,
                    depth_slice: None,
                    resolve_target: Some(&screen),
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color {
                            r: 0.013,
                            g: 0.010,
                            b: 0.022,
                            a: 1.,
                        }),
                        store: w::StoreOp::Discard,
                    },
                })];
                let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                    color_attachments: if first { &[] } else { &targets },
                    depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                        view: if first { &shade } else { &depth },
                        depth_ops: Some(w::Operations {
                            load: w::LoadOp::Clear(1.),
                            store: w::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                pass.set_pipeline(if first { &shadow } else { &paint });
                pass.set_vertex_buffer(0, vb.slice(..));
                pass.set_index_buffer(ib.slice(..), w::IndexFormat::Uint32);
                pass.set_bind_group(0, if first { &light_group } else { &group }, &[]);
                pass.draw_indexed(0..solid, 0, 0..1);
                if !first && solid < ix.len() as u32 {
                    pass.set_pipeline(&glass);
                    pass.set_bind_group(0, &glass_group, &[]);
                    pass.draw_indexed(solid..ix.len() as u32, 0, 0..1);
                }
            }
            encoder.copy_texture_to_buffer(
                color.as_image_copy(),
                w::TexelCopyBufferInfo {
                    buffer: &download,
                    layout: w::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(W * 4),
                        rows_per_image: Some(H),
                    },
                },
                color.size(),
            );
            queue.submit([encoder.finish()]);
            download
                .slice(..)
                .map_async(w::MapMode::Read, |r| r.unwrap());
            device.poll(w::PollType::wait_indefinitely()).unwrap();
            let path = env::var("SCENE_OUT").unwrap_or(".".into());
            std::fs::create_dir_all(&path).expect("create destination directory");
            let mut png = png::Encoder::new(
                BufWriter::new(File::create(Path::new(&path).join(format!("{name}.png"))).unwrap()),
                W,
                H,
            );
            png.set_color(png::ColorType::Rgba);
            let mut writer = png.write_header().unwrap();
            writer
                .write_image_data(&download.slice(..).get_mapped_range().unwrap())
                .unwrap();
            writer.finish().unwrap();
            download.unmap();
        }
    })
}
fn floor(asset: &mut Asset) {
    let vertices = [[-50., -50.], [-50., 50.], [50., 50.], [50., -50.]].map(|[x, z]| Vertex {
        position: [x, -0.001, z],
        normal: [0., 1., 0.],
        uv: [x, z],
    });
    asset.parts.push(Part {
        material: "studio".into(),
        color: [0.19, 0.18, 0.21, 1.],
        roughness: 0.68,
        metal: 0.0,
        emission: 0.,
        vertices: vertices.into(),
        indices: vec![0, 1, 2, 0, 2, 3],
    });
}
