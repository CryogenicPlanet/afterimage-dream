//! Evolve a two-band, gravity/capillary wave spectrum entirely on the GPU.
//! Its cost is independent of the area of water visible, the number of
//! cameras and the number of rivers. The stage's region-specific binding
//! doubles as the fountain normal map indoors.
use super::*;
use glam::Vec2;
use std::f32::consts::TAU;

const SIZE: u32 = 256;
const LEVELS: u32 = 9;
const BANDS: u32 = 2;
const SLOPES: [f32; 2] = [0.048, 0.018];

fn seeds() -> Vec<[f32; 4]> {
    let mut out = Vec::with_capacity((SIZE * SIZE * BANDS) as usize);
    let mut state = 417_431u32;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as f32 / u32::MAX as f32
    };
    for (id, span) in [9.6, 1.12].into_iter().enumerate() {
        let start = out.len();
        let mut variance = 0.;
        let wind = Vec2::new(0.89, 0.46).normalize();
        for y in 0..SIZE {
            for x in 0..SIZE {
                let index = |i| {
                    if i < SIZE / 2 {
                        i as f32
                    } else {
                        i as f32 - SIZE as f32
                    }
                };
                let k = Vec2::new(index(x), index(y)) * (TAU / span);
                let q = k.length();
                if q == 0. || x == SIZE / 2 || y == SIZE / 2 {
                    out.push([0.; 4]);
                    continue;
                }
                // Phillips envelope with a soft directional lobe. Some
                // backward energy keeps crossing wave trains alive.
                let alignment = (k.dot(wind) / q).max(0.);
                let direction = 0.08 + 0.92 * alignment.powi(3);
                let long = if id == 0 { 4.1 } else { 55. };
                let short = if id == 0 { 38. } else { 275. };
                let decay = (-(long / q).powi(2) - (q / short).powi(2)).exp();
                let r = (-2. * random().max(1e-7).ln() * direction * decay).sqrt() / (q * q);
                let (s, c) = (TAU * random()).sin_cos();
                out.push([r * c, r * s, k.x, k.y]);
                variance += 2. * (r * q).powi(2);
            }
        }
        let scale = SLOPES[id] / variance.sqrt();
        for a in &mut out[start..] {
            a[0] *= scale;
            a[1] *= scale;
        }
    }
    out
}

pub(super) struct Spectrum {
    pub view: gpu::TextureView,
    clock: gpu::Buffer,
    rows: gpu::ComputePipeline,
    columns: gpu::ComputePipeline,
    filter: gpu::ComputePipeline,
    x: gpu::BindGroup,
    y: gpu::BindGroup,
    mips: Vec<gpu::BindGroup>,
    last: Option<f32>,
}

impl Spectrum {
    pub fn new(d: &gpu::Device) -> Self {
        let shader = d.create_shader_module(gpu::include_wgsl!("spectrum.wgsl"));
        let build = |name| {
            d.create_compute_pipeline(&gpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: None,
                module: &shader,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let rows = build("horizontal");
        let columns = build("vertical");
        let filter = build("downsample");
        let texture = d.create_texture(&gpu::TextureDescriptor {
            label: Some("Gravity waves and capillaries"),
            size: gpu::Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: BANDS,
            },
            mip_level_count: LEVELS,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format: pipeline::HDR,
            usage: Tex::TEXTURE_BINDING | Tex::STORAGE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let view = texture.create_view(&Default::default());
        let mip = |i| {
            texture.create_view(&gpu::TextureViewDescriptor {
                base_mip_level: i,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let initial = d.create_buffer_init(&gpu::util::BufferInitDescriptor {
            label: Some("Water spectrum"),
            contents: cast_slice(&seeds()),
            usage: Use::STORAGE,
        });
        let clock = storage(d, "Water clock", Use::UNIFORM, 16);
        let mid = storage(
            d,
            "Fourier rows",
            Use::STORAGE,
            (SIZE * SIZE * BANDS * 16) as u64,
        );
        let x = group(
            d,
            &rows.get_bind_group_layout(0),
            &[
                initial.as_entire_binding(),
                mid.as_entire_binding(),
                clock.as_entire_binding(),
            ],
        );
        let y = d.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Water columns"),
            layout: &columns.get_bind_group_layout(0),
            entries: &[
                gpu::BindGroupEntry {
                    binding: 1,
                    resource: mid.as_entire_binding(),
                },
                gpu::BindGroupEntry {
                    binding: 3,
                    resource: TV(&mip(0)),
                },
            ],
        });
        let mips = (1..LEVELS)
            .map(|i| {
                pipeline::group_from(
                    d,
                    &filter.get_bind_group_layout(0),
                    &[TV(&mip(i)), TV(&mip(i - 1))],
                    3,
                )
            })
            .collect();
        Self {
            view,
            clock,
            rows,
            columns,
            filter,
            x,
            y,
            mips,
            last: None,
        }
    }
    pub fn evolve(
        &mut self,
        cmd: &mut gpu::CommandEncoder,
        q: &gpu::Queue,
        time: f32,
        times: &mut gpu_profile::Passes,
    ) {
        if self.last == Some(time) {
            return;
        }
        self.last = Some(time);
        q.write_buffer(&self.clock, 0, bytes_of(&[time, 0., 0., 0.]));
        let mut pass = cmd.begin_compute_pass(&gpu::ComputePassDescriptor {
            label: Some("Disperse ripples"),
            timestamp_writes: times.compute("spectrum"),
        });
        for (pipeline, group) in [(&self.rows, &self.x), (&self.columns, &self.y)] {
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(SIZE, BANDS, 1);
        }
        pass.set_pipeline(&self.filter);
        for (i, group) in self.mips.iter().enumerate() {
            let n = (SIZE >> (i + 1)).div_ceil(8);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(n, n, BANDS);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waves_are_finite_zero_mean_and_have_the_requested_energy() {
        let waves = seeds();
        assert_eq!(waves, seeds());
        for (band, slope) in waves
            .as_chunks::<{ (SIZE * SIZE) as usize }>()
            .0
            .iter()
            .zip(SLOPES)
        {
            assert_eq!(band[0], [0.; 4]);
            let power = band
                .iter()
                .map(|[r, i, x, y]| 2. * (r * r + i * i) * (x * x + y * y))
                .sum::<f32>();
            assert!((power.sqrt() - slope).abs() < 1e-5);
        }
    }
}
