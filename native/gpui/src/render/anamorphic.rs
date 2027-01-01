//! Anamorphic cinema glass in front of the film, see anamorphic.wgsl. Its targets exist
//! only while the lens is on, and without it the film reads the scene directly.
use super::{Negatives, Targets, attachment, gpu, gpu_profile, pipeline, target};

const STEPS: usize = 9;

pub(super) struct Glass {
    steps: [(gpu::TextureView, gpu::BindGroup); STEPS],
    /// The film's own bindings, with the light that came through this lens.
    pub film: gpu::BindGroup,
}

impl Glass {
    pub fn new(film: &Negatives, t: &Targets) -> Self {
        let rgb = pipeline::hdr_rgb(film.device);
        let make = |across: u32, down: u32, format| {
            target(
                film.device,
                (t.w / across).max(1),
                (t.h / down).max(1),
                format,
                gpu::TextureUsages::TEXTURE_BINDING,
            )
            .create_view(&Default::default())
        };
        let short = make(16, 4, rgb);
        let middle = make(64, 4, rgb);
        let long = make(64, 4, rgb);
        let reduced = make(64, 64, rgb);
        let veil = make(64, 64, rgb);
        let stray = make(16, 4, rgb);
        let halves = make(2, 2, pipeline::HDR);
        let defocused = make(2, 2, pipeline::HDR);
        let light = make(1, 1, pipeline::HDR);
        let no = &t.fallback;
        let reading = &t.spill[5];
        let plain = |source| film.group(source, [no, no, no, no, no, no, no]);
        let [emitters, wide, ..] = &t.diffusion;
        let steps = [
            (short.clone(), plain(emitters)),
            (middle.clone(), plain(&short)),
            (long.clone(), plain(&middle)),
            (reduced.clone(), plain(wide)),
            (veil.clone(), plain(&reduced)),
            (
                stray.clone(),
                film.group(no, [&short, &veil, &middle, no, &long, no, no]),
            ),
            (
                halves.clone(),
                film.group(&t.hdr, [no, wide, no, no, no, reading, no]),
            ),
            (defocused.clone(), plain(&halves)),
            (
                light.clone(),
                film.group(&t.hdr, [&stray, no, no, &defocused, no, reading, no]),
            ),
        ];
        Self {
            steps,
            film: film.group(&light, t.spill.each_ref()),
        }
    }

    pub fn expose(
        &self,
        cmd: &mut gpu::CommandEncoder,
        pipes: &[pipeline::ReadyPipeline; 8],
        times: &mut gpu_profile::Passes,
    ) {
        let [
            spark,
            streak,
            reduce,
            veil,
            stray,
            prefilter,
            gather,
            compose,
        ] = pipes;
        let order = [
            spark, streak, streak, reduce, veil, stray, prefilter, gather, compose,
        ];
        const NAMES: [&str; STEPS] = [
            "alfa_spark",
            "alfa_streak",
            "alfa_long",
            "alfa_reduce",
            "alfa_veil",
            "alfa_stray",
            "alfa_prefilter",
            "alfa_gather",
            "alfa_compose",
        ];
        for (((dst, group), pipe), name) in self.steps.iter().zip(order).zip(NAMES) {
            let mut r = cmd.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Anamorphic glass"),
                timestamp_writes: times.render(name),
                color_attachments: &[attachment(dst)],
                ..Default::default()
            });
            r.set_pipeline(pipe);
            r.set_bind_group(0, group, &[]);
            r.draw(0..3, 0..1);
        }
    }
}
