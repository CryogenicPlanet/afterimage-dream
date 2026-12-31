//! Photographs the room from where the water stands, so that it can mirror and
//! bend what the camera cannot see.
use super::{
    Frame, LightingResources, TV, Tex, Use, attachment, gpu, gpu_profile, pipeline, portals::VIEWS,
    storage,
};
use glam::{Mat4, Vec3, Vec4};

const FACES: [(Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::Y),
    (Vec3::NEG_X, Vec3::Y),
    (Vec3::Y, Vec3::Z),
    (Vec3::NEG_Y, Vec3::Z),
    (Vec3::Z, Vec3::Y),
    (Vec3::NEG_Z, Vec3::Y),
];
const FACE: u32 = 256;
const FOLDED: u32 = 512;
/// The room hardly changes. One face now and then keeps up with the lights.
const REST: u32 = 10;

pub(super) struct Probe {
    /// One buffer per camera, and a spare as `LightingResources` expects.
    frames: [gpu::Buffer; VIEWS],
    pub common: [gpu::BindGroup; VIEWS],
    pub valley: [gpu::BindGroup; VIEWS],
    faces: [gpu::TextureView; 6],
    depth: gpu::TextureView,
    fold: (gpu::RenderPipeline, gpu::BindGroup),
    mips: Mips,
    top: gpu::TextureView,
    pub map: gpu::TextureView,
    taken: u32,
    waited: u32,
}

/// Every level of a picture after the first, each with a view of the one before.
pub(super) type Mips = Vec<(gpu::TextureView, gpu::BindGroup)>;
pub(super) fn mips(
    d: &gpu::Device,
    p: &pipeline::Pipelines,
    texture: &gpu::Texture,
    sampler: &gpu::Sampler,
) -> (gpu::TextureView, Mips) {
    let level = |i| {
        texture.create_view(&gpu::TextureViewDescriptor {
            base_mip_level: i,
            mip_level_count: Some(1),
            ..Default::default()
        })
    };
    let rest = (1..texture.mip_level_count())
        .map(|i| {
            let finer = [TV(&level(i - 1)), super::S(sampler)];
            (level(i), pipeline::group(d, &p.mip, &finer))
        })
        .collect();
    (level(0), rest)
}

impl Probe {
    pub(super) fn new(
        d: &gpu::Device,
        p: &pipeline::Pipelines,
        lighting: &LightingResources,
        skin: &gpu::Buffer,
        [near, far]: [(&gpu::TextureView, &gpu::TextureView); 2],
        ultra: bool,
    ) -> Self {
        let frames = std::array::from_fn(|_| {
            storage(
                d,
                "Camera in the water",
                Use::UNIFORM,
                size_of::<Frame>() as u64,
            )
        });
        let groups = |(shadow, ripples)| {
            lighting.groups(d, &p.common, &frames, skin, (shadow, ripples, None), ultra)
        };
        let (common, valley) = (groups(near), groups(far));
        let texture = |label, size, layers, mips| {
            d.create_texture(&gpu::TextureDescriptor {
                label: Some(label),
                size: gpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: layers,
                },
                dimension: gpu::TextureDimension::D2,
                mip_level_count: mips,
                sample_count: 1,
                format: pipeline::HDR,
                usage: Tex::TEXTURE_BINDING | Tex::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let cube = texture("Room around the water", FACE, 6, 1);
        let folded = texture("Room around the water, folded", FOLDED, 1, 7);
        let sampler = d.create_sampler(&gpu::SamplerDescriptor {
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            ..Default::default()
        });
        let shader = d.create_shader_module(gpu::include_wgsl!("probe.wgsl"));
        let fold = d.create_render_pipeline(&gpu::RenderPipelineDescriptor {
            label: Some("Fold the room"),
            layout: None,
            vertex: gpu::VertexState {
                module: &shader,
                entry_point: Some("whole"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(gpu::FragmentState {
                module: &shader,
                entry_point: Some("fold"),
                targets: &[Some(pipeline::HDR.into())],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let every = cube.create_view(&gpu::TextureViewDescriptor {
            dimension: Some(gpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let bind = pipeline::group(
            d,
            &fold.get_bind_group_layout(0),
            &[TV(&every), super::S(&sampler)],
        );
        let (top, mips) = mips(d, p, &folded, &sampler);
        Self {
            frames,
            common,
            valley,
            faces: std::array::from_fn(|i| {
                cube.create_view(&gpu::TextureViewDescriptor {
                    dimension: Some(gpu::TextureViewDimension::D2),
                    base_array_layer: i as u32,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            }),
            depth: super::target(d, FACE, FACE, pipeline::DEPTH, Tex::empty())
                .create_view(&Default::default()),
            fold: (fold, bind),
            mips,
            top,
            map: folded.create_view(&Default::default()),
            taken: 0,
            waited: 0,
        }
    }

    pub(super) fn refresh(&mut self) {
        self.taken = 0;
        self.waited = 0;
    }

    /// The cameras to expose this time. A still wants all of them at once. In
    /// play the first drops have barely risen when the last face is ready.
    pub(super) fn due(
        &mut self,
        q: &gpu::Queue,
        stage: &Frame,
        at: Vec3,
        live: bool,
    ) -> Vec<(usize, Frame)> {
        self.waited += 1;
        let n = match self.taken {
            0..6 if live => 2,
            0..6 => 6,
            _ if self.waited < REST => 0,
            _ => 1,
        };
        if n > 0 {
            self.waited = 0;
        }
        (0..n)
            .map(|_| {
                let face = self.taken as usize % 6;
                // Keep counting past the first round without ever wrapping to it.
                self.taken = if self.taken == 11 { 6 } else { self.taken + 1 };
                let (ahead, above) = FACES[face];
                let mut view = *stage;
                view.vp = Mat4::perspective_rh(90_f32.to_radians(), 1., 0.12, 1440.)
                    * Mat4::look_to_rh(at, ahead, above);
                view.inv = view.vp.inverse();
                view.eye_time = at.extend(stage.eye_time.w);
                view.screen[0] = FACE as f32;
                view.screen[1] = FACE as f32;
                view.screen[2] = 1.;
                view.scene[2] = 4.;
                view.mood.z = 0.;
                view.clip = Vec4::W;
                view.jitter = Vec4::ZERO;
                q.write_buffer(&self.frames[face], 0, bytemuck::bytes_of(&view));
                (face, view)
            })
            .collect()
    }

    /// Depth alone, before the picture of the same face.
    pub(super) fn measure<'a>(
        &self,
        cmd: &'a mut gpu::CommandEncoder,
        times: &mut gpu_profile::Passes,
    ) -> gpu::RenderPass<'a> {
        cmd.begin_render_pass(&gpu::RenderPassDescriptor {
            label: Some("Depth around the water"),
            timestamp_writes: times.render("water_around_z"),
            color_attachments: &[],
            depth_stencil_attachment: Some(self.depth(gpu::LoadOp::Clear(1.))),
            ..Default::default()
        })
    }

    pub(super) fn expose<'a>(
        &self,
        cmd: &'a mut gpu::CommandEncoder,
        face: usize,
        times: &mut gpu_profile::Passes,
    ) -> gpu::RenderPass<'a> {
        cmd.begin_render_pass(&gpu::RenderPassDescriptor {
            label: Some("Room around the water"),
            timestamp_writes: times.render("water_around"),
            color_attachments: &[attachment(&self.faces[face])],
            depth_stencil_attachment: Some(self.depth(gpu::LoadOp::Load)),
            ..Default::default()
        })
    }

    fn depth(&self, load: gpu::LoadOp<f32>) -> gpu::RenderPassDepthStencilAttachment<'_> {
        gpu::RenderPassDepthStencilAttachment {
            view: &self.depth,
            depth_ops: Some(gpu::Operations {
                load,
                store: gpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }
    }

    pub(super) fn develop(&self, cmd: &mut gpu::CommandEncoder, p: &pipeline::Pipelines) {
        let first = (&self.top, &self.fold.1);
        for (i, (dst, bind)) in std::iter::once(first)
            .chain(self.mips.iter().map(|(v, b)| (v, b)))
            .enumerate()
        {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Fold the room"),
                color_attachments: &[attachment(dst)],
                ..Default::default()
            });
            r.set_pipeline(if i == 0 { &self.fold.0 } else { &p.downsample });
            r.set_bind_group(0, bind, &[]);
            r.draw(0..3, 0..1);
        }
    }
}
