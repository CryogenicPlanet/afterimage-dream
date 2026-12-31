//! Carve and expose the far country on the GPU when the renderer starts.
//! skylight.wgsl owns the terrain, sky.wgsl lights the result every frame.
use super::*;

const COLUMNS: u32 = 8192;
const ROWS: u32 = 1952;
/// Two relief maps, two horizon maps, the outline and two cloud maps.
const HEIGHT: u32 = 2 * (704 + 352) + 4 + 2 * CLOUDS;
const CLOUDS: u32 = 896;
/// Columns of each erosion grid and the steps spent on it.
const LEVELS: [(u32, u32); 4] = [(256, 500), (512, 300), (1024, 200), (2048, 120)];
const AVALANCHES: u32 = 90;

pub(super) fn panorama(d: &gpu::Device, q: &gpu::Queue) -> gpu::TextureView {
    let shader = d.create_shader_module(gpu::include_wgsl!("skylight.wgsl"));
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
    let mut cmd = d.create_command_encoder(&Default::default());
    // Bind only what an entry point declares. The numbers match the shader.
    let run_on = |cmd: &mut gpu::CommandEncoder,
                  pipeline: &gpu::ComputePipeline,
                  items: &[(u32, gpu::BindingResource)],
                  size| {
        let entries: Vec<_> = items
            .iter()
            .map(|(binding, resource)| gpu::BindGroupEntry {
                binding: *binding,
                resource: resource.clone(),
            })
            .collect();
        let group = d.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Watershed"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let (w, h): (u32, u32) = size;
        let mut pass = cmd.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(w, h, 1);
    };
    let (uplift, refine, carve) = (build("uplift"), build("refine"), build("carve"));
    let mut land: Option<(gpu::Buffer, gpu::Buffer)> = None;
    let mut coarse = [0; 2];
    for (columns, steps) in LEVELS {
        let size = [columns, columns * 61 / 128];
        let plan = init(d, "Watershed", Use::UNIFORM, cast_slice(&[size, coarse]));
        let cells = || {
            storage(
                d,
                "Watershed",
                Use::STORAGE,
                (size[0] * size[1] * 16) as u64,
            )
        };
        let (mut from, mut to, crust) = (cells(), cells(), cells());
        let groups = (size[0].div_ceil(8), size[1].div_ceil(8));
        let start = [
            (0, plan.as_entire_binding()),
            (2, from.as_entire_binding()),
            (3, crust.as_entire_binding()),
        ];
        if let Some((_, last)) = &land {
            let mut items = start.to_vec();
            items.push((1, last.as_entire_binding()));
            run_on(&mut cmd, &refine, &items, groups);
        } else {
            run_on(&mut cmd, &uplift, &start, groups);
        }
        for _ in 0..steps {
            let step = [
                (0, plan.as_entire_binding()),
                (1, from.as_entire_binding()),
                (2, to.as_entire_binding()),
                (3, crust.as_entire_binding()),
            ];
            run_on(&mut cmd, &carve, &step, groups);
            std::mem::swap(&mut from, &mut to);
        }
        if columns == LEVELS[LEVELS.len() - 1].0 {
            let (snowfall, settle) = (build("snowfall"), build("settle"));
            for i in 0..=AVALANCHES {
                let step = [
                    (0, plan.as_entire_binding()),
                    (1, from.as_entire_binding()),
                    (2, to.as_entire_binding()),
                ];
                run_on(&mut cmd, if i == 0 { &snowfall } else { &settle }, &step, groups);
                std::mem::swap(&mut from, &mut to);
            }
        }
        coarse = size;
        land = Some((plan, from));
        // Submit each erosion level so transient scratch grids can be freed
        // before allocating the next finer grid or the 64 MB sightline buffer.
        q.submit([cmd.finish()]);
        cmd = d.create_command_encoder(&Default::default());
    }
    let atlas = d
        .create_texture(&gpu::TextureDescriptor {
            label: Some("Mountain light"),
            size: gpu::Extent3d {
                width: COLUMNS,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D2,
            format: gpu::TextureFormat::Rgba8Unorm,
            usage: Tex::TEXTURE_BINDING | Tex::STORAGE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default());
    let (plan, ground) = land.expect("the grids are not empty");
    let reach = storage(
        d,
        "Sightlines",
        Use::STORAGE,
        u64::from(COLUMNS) * u64::from(ROWS) * 4,
    );
    let out = (5, TV(&atlas));
    {
        let view = [
            (0, plan.as_entire_binding()),
            (1, ground.as_entire_binding()),
        ];
        let sight = (4, reach.as_entire_binding());
        let mut paint = |name, extra: &[(u32, gpu::BindingResource)], size| {
            run_on(&mut cmd, &build(name), &[&view[..], extra].concat(), size);
        };
        paint(
            "sightlines",
            std::slice::from_ref(&sight),
            (COLUMNS / 64, 1),
        );
        paint(
            "expose",
            &[sight.clone(), out.clone()],
            (COLUMNS / 8, 704 / 8),
        );
        paint("shelter", &[sight, out.clone()], (COLUMNS / 8, 352 / 8));
        paint("outline", std::slice::from_ref(&out), (COLUMNS * 2 / 64, 1));
    }
    q.submit([cmd.finish()]);
    drop(reach);
    drop(ground);
    drop(plan);
    cmd = d.create_command_encoder(&Default::default());
    // Round cloud heads that repeat in all three directions.
    const HEADS: u32 = 128;
    let heads = d
        .create_texture(&gpu::TextureDescriptor {
            label: Some("Cloud heads"),
            size: gpu::Extent3d {
                width: HEADS,
                height: HEADS,
                depth_or_array_layers: HEADS,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: gpu::TextureDimension::D3,
            format: gpu::TextureFormat::Rgba8Unorm,
            usage: Tex::STORAGE_BINDING | Tex::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default());
    run_on(
        &mut cmd,
        &build("vapour"),
        &[(6, TV(&heads))],
        (HEADS / 8, HEADS * HEADS / 8),
    );
    let tiled = d.create_sampler(&gpu::SamplerDescriptor {
        address_mode_u: gpu::AddressMode::Repeat,
        address_mode_v: gpu::AddressMode::Repeat,
        address_mode_w: gpu::AddressMode::Repeat,
        mag_filter: gpu::FilterMode::Linear,
        min_filter: gpu::FilterMode::Linear,
        ..Default::default()
    });
    let sky = [
        out,
        (7, TV(&heads)),
        (8, gpu::BindingResource::Sampler(&tiled)),
    ];
    run_on(&mut cmd, &build("billow"), &sky, (COLUMNS / 8, CLOUDS / 8));
    q.submit([cmd.finish()]);
    atlas
}
