//! Every venue bakes a small, directional field from its actual fittings.
//! Encoded in two filterable textures so sampling it on fabric, skin and air
//! costs the same with a hundred sconces as with one. Only edited rooms rebake.
use crate::{
    geometry::{Instance, Shape},
    hotel::Hotel,
    navigation::Solid,
    stage::Lamp,
};
use glam::{Vec3, Vec4, vec3};
use rayon::prelude::*;
use std::collections::VecDeque;
use wgpu::{
    Device, Extent3d, Queue, TexelCopyBufferLayout, Texture, TextureDescriptor, TextureDimension,
    TextureFormat, TextureUsages,
};

/// The box of baked light. frame.wgsl repeats its corner and spacing.
pub(super) const GRID: [u32; 3] = [160, 32, 112];
pub(super) const ORIGIN: Vec3 = vec3(-25.6, -1., -17.92);
pub(super) const SPACING: f32 = 0.32;
const FULL_SLICE: usize = GRID[0] as usize * GRID[1] as usize;
const CELLS: usize = FULL_SLICE * GRID[2] as usize;

fn texture(device: &Device) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: Some("Lamp field"),
        dimension: TextureDimension::D3,
        size: Extent3d {
            width: GRID[0],
            height: GRID[1],
            depth_or_array_layers: GRID[2],
        },
        format: TextureFormat::Rgba8Unorm,
        usage: TextureUsages::COPY_DST | TextureUsages::TEXTURE_BINDING,
        sample_count: 1,
        mip_level_count: 2,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}
fn visit(grid: [u32; 3], spacing: f32, center: Vec3, radius: Vec3, mut f: impl FnMut(usize, Vec3)) {
    let voxel = (center - ORIGIN) / spacing - Vec3::splat(0.5);
    let (lo, hi) = (
        (voxel - radius / spacing).floor().as_uvec3().to_array(),
        (voxel + radius / spacing).ceil().as_uvec3().to_array(),
    );
    for z in lo[2]..=hi[2].min(grid[2] - 1) {
        for y in lo[1]..=hi[1].min(grid[1] - 1) {
            let base = (z * grid[1] + y) * grid[0];
            for x in lo[0]..=hi[0].min(grid[0] - 1) {
                let delta = (voxel - vec3(x as f32, y as f32, z as f32)) * spacing;
                f((base + x) as usize, delta);
            }
        }
    }
}
// Mip 1 covers the same volume at 64 cm. Opaque slabs bound a small
// diffuse transport solve. Work in object space so a rotated partition
// only blocks its footprint, and use the live finish for colour bleeding.
const COARSE: [u32; 3] = [GRID[0] / 2, GRID[1] / 2, GRID[2] / 2];
const WIDTH: usize = COARSE[0] as usize;
const ROWS: usize = COARSE[1] as usize;
const SLICE: usize = WIDTH * ROWS;
const COUNT: usize = SLICE * COARSE[2] as usize;

const _: () = assert!(SLICE <= u16::MAX as usize);
#[inline]
fn qualifies_block(b: &Instance) -> Option<([Vec3; 3], Vec3)> {
    if b.motion != [0.; 4] {
        return None;
    }
    let m = b.transform;
    let axes = [
        m.x_axis.truncate(),
        m.y_axis.truncate(),
        m.z_axis.truncate(),
    ];
    let size = Vec3::from_array(axes.map(Vec3::length));
    if size.min_element() < 0.04 || size.cmpgt(Vec3::splat(0.55)).bitmask().count_ones() < 2 {
        return None;
    }
    Some((axes, size))
}
fn surfaces(blocks: &[Instance]) -> Box<[Vec4]> {
    let mut surface = vec![Vec4::ZERO; COUNT];
    for b in blocks {
        let Some((axes, size)) = qualifies_block(b) else {
            continue;
        };
        let m = b.transform;
        let local =
            glam::Mat3::from_cols(axes[0] / size.x, axes[1] / size.y, axes[2] / size.z).transpose();
        let half = (size * 0.5).max(Vec3::splat(SPACING + 0.001));
        let radius = local.transpose().abs() * half;
        let rgb = Vec4::from_array(b.tint)
            .truncate()
            .clamp(Vec3::ZERO, Vec3::ONE);
        let reflectance = rgb.powf(2.2) * (1. - b.params[1].clamp(0., 1.) * 0.8);
        visit(COARSE, SPACING * 2., m.w_axis.truncate(), radius, |i, p| {
            if (local * p).abs().cmple(half).all() {
                surface[i] = reflectance.extend(1.);
            }
        });
    }
    surface.into_boxed_slice()
}

// Compute how much of the sky reaches the floor through openings. Spread
// each overhead sample over a widening cone as it travels downwards.
fn sky_access(surface: &[Vec4]) -> Box<[f32]> {
    let mut visibility: Vec<_> = surface.iter().map(|s| 1. - s.w).collect();
    for y in (1..ROWS - 1).rev() {
        for z in 1..COARSE[2] as usize - 1 {
            for x in 1..WIDTH - 1 {
                let i = z * SLICE + y * WIDTH + x;
                let a = i + WIDTH;
                visibility[i] *= 0.40 * visibility[a]
                    + 0.15
                        * (visibility[a - 1]
                            + visibility[a + 1]
                            + visibility[a - SLICE]
                            + visibility[a + SLICE]);
            }
        }
    }
    visibility.into_boxed_slice()
}

// Store the room and the sky separately. Power and daylight can change
// without re-projecting any lamps or touching the scene's geometry.
fn diffuse_from_coarse(
    surface: &[Vec4],
    sky_access: &[f32],
    coarse_energy: &[Vec4],
    coarse_dir: &[Vec4],
) -> [Box<[u32]>; 2] {
    let interior_z = COARSE[2] as usize - 2;
    let interior_range = SLICE..(COARSE[2] as usize - 1) * SLICE;
    let mut source = vec![[Vec4::ZERO; 2]; COUNT];
    let mut slice_cells: Vec<Vec<u16>> = vec![Vec::new(); interior_z];
    let key_dir = vec3(-0.41, 1., 0.28).normalize();
    let normals = [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ];

    source[interior_range.clone()]
        .par_chunks_mut(SLICE)
        .zip(slice_cells.par_iter_mut())
        .enumerate()
        .for_each(|(zi, (src_slice, local_cells))| {
            let z = zi + 1;
            let z_base = z * SLICE;
            local_cells.reserve(SLICE);
            for y in 1..ROWS - 1 {
                let row_off = y * WIDTH;
                for x in 1..WIDTH - 1 {
                    let off = row_off + x;
                    let i = z_base + off;
                    if surface[i].w != 0. {
                        continue;
                    }
                    local_cells.push(off as u16);
                    let neighbours = [i - 1, i + 1, i - WIDTH, i + WIDTH, i - SLICE, i + SLICE];
                    if neighbours.iter().all(|&j| surface[j].w == 0.) {
                        continue;
                    }
                    let light = coarse_energy[i].truncate();
                    let d = coarse_dir[i];
                    let incoming = d.truncate() / d.w.max(0.001);
                    let mut acc = [Vec4::ZERO; 2];
                    for (j, n) in neighbours.into_iter().zip(normals) {
                        if surface[j].w == 0. {
                            continue;
                        }
                        let albedo = surface[j].truncate();
                        let e = light * (0.28 + 0.72 * incoming.dot(n)).max(0.);
                        // Include the stage's ambient and overhead key. Limit
                        // geometric spill from a probe right next to a bulb.
                        let key = key_dir.dot(n).max(0.);
                        let ambient = vec3(0.018, 0.017, 0.040) * (0.81 + 0.36 * n.y)
                            + vec3(0.081, 0.056, 0.042) * key;
                        let lamp = e / (1. + 0.32 * e.max_element()) + ambient;
                        let sky = vec3(0.69, 0.85, 1.)
                            * ((0.45 + n.y * 0.41) * (0.14 + 0.86 * sky_access[i]));
                        let lit = albedo * lamp * (1. / 6.);
                        let sun = albedo * sky * (1. / 6.);
                        // Keep the relative contributions of the three face axes
                        // beside the colour. The third weight is implicit.
                        let weight = (lit + sun).element_sum();
                        acc[0] += lit.extend(n.x.abs() * weight);
                        acc[1] += sun.extend(n.z.abs() * weight);
                    }
                    src_slice[off] = acc;
                }
            }
        });

    // A damped six-face stencil broadens the return into the air. Never
    // update solid voxels, even if one side is intensely illuminated.
    // Step 0 reads directly from `source` to avoid a full 2.3 MiB clone.
    let step = |src: &[[Vec4; 2]], read: &[[Vec4; 2]], write: &mut [[Vec4; 2]]| {
        write[interior_range.clone()]
            .par_chunks_mut(SLICE)
            .zip(src[interior_range.clone()].par_chunks(SLICE))
            .zip(slice_cells.par_iter())
            .enumerate()
            .for_each(|(zi, ((next_slice, src_slice), local_cells))| {
                let z_base = (zi + 1) * SLICE;
                for &off_u16 in local_cells {
                    let off = off_u16 as usize;
                    let i = z_base + off;
                    for k in 0..2 {
                        let sum = read[i - 1][k]
                            + read[i + 1][k]
                            + read[i - WIDTH][k]
                            + read[i + WIDTH][k]
                            + read[i - SLICE][k]
                            + read[i + SLICE][k];
                        next_slice[off][k] = src_slice[off][k] + sum * (0.88 / 6.);
                    }
                }
            });
    };

    let mut flux = vec![[Vec4::ZERO; 2]; COUNT];
    let mut next = vec![[Vec4::ZERO; 2]; COUNT];
    step(&source, &source, &mut flux);
    for _ in 1..10 {
        step(&source, &flux, &mut next);
        std::mem::swap(&mut flux, &mut next);
    }

    // Square-root encoding preserves dim coloured bounces in RGBA8.
    let mut lamps = vec![0u32; COUNT];
    let mut sky = vec![0u32; COUNT];
    lamps
        .par_chunks_mut(SLICE)
        .zip(sky.par_chunks_mut(SLICE))
        .zip(flux.par_chunks(SLICE))
        .for_each(|((l_out, s_out), f_in)| {
            for i in 0..SLICE {
                let [a, s] = f_in[i];
                let total = (a + s).truncate().element_sum().max(0.00001);
                l_out[i] = encode(a.map(f32::sqrt).with_w(a.w / total));
                s_out[i] = encode(s.map(f32::sqrt).with_w(s.w / total));
            }
        });
    [lamps.into_boxed_slice(), sky.into_boxed_slice()]
}

#[inline(always)]
fn encode(c: Vec4) -> u32 {
    let [r, g, b, a] = (c.clamp(Vec4::ZERO, Vec4::ONE) * 255. + Vec4::splat(0.5))
        .as_uvec4()
        .to_array();
    r | (g << 8) | (b << 16) | (a << 24)
}

#[inline(always)]
fn encode_u8(v: f32) -> u32 {
    (v.clamp(0., 1.) * 255. + 0.5) as u32
}

#[derive(PartialEq)]
struct PreparedLamp {
    voxel: Vec3,
    lo: [u32; 3],
    hi: [u32; 3],
    intensity: Vec3,
    axis: Vec3,
    has_axis: bool,
    r2: f32,
    core2: f32,
}

fn prepare_lamps(lamps: &[Lamp]) -> Vec<PreparedLamp> {
    let mut out = Vec::with_capacity(lamps.len());
    for l in lamps {
        let voxel = (l.at - ORIGIN) / SPACING - Vec3::splat(0.5);
        let rad = Vec3::splat(l.radius) / SPACING;
        let lo = (voxel - rad).floor().as_uvec3().to_array();
        let hi_raw = (voxel + rad).ceil().as_uvec3().to_array();
        let hi = [
            hi_raw[0].min(GRID[0] - 1),
            hi_raw[1].min(GRID[1] - 1),
            hi_raw[2].min(GRID[2] - 1),
        ];
        if lo[0] > hi[0] || lo[1] > hi[1] || lo[2] > hi[2] {
            continue;
        }
        out.push(PreparedLamp {
            voxel,
            lo,
            hi,
            intensity: l.intensity,
            axis: l.axis,
            has_axis: l.axis != Vec3::ZERO,
            r2: l.radius * l.radius,
            core2: l.core * l.core,
        });
    }
    out
}

#[derive(PartialEq)]
struct PreparedSolid {
    voxel: Vec3,
    lo: [u32; 3],
    hi: [u32; 3],
    extent: Vec3,
    r2: f32,
}

fn prepare_solids(solids: &[Solid]) -> Vec<PreparedSolid> {
    let mut out = Vec::with_capacity(solids.len());
    for s in solids {
        if s.size.y < 0.07 {
            continue;
        }
        let extent = s.size * 0.5;
        let radius = (s.size.max_element() * 0.45).clamp(0.42, 1.52);
        let voxel = (s.center - ORIGIN) / SPACING - Vec3::splat(0.5);
        let rad = (extent + Vec3::splat(radius)) / SPACING;
        let lo = (voxel - rad).floor().as_uvec3().to_array();
        let hi_raw = (voxel + rad).ceil().as_uvec3().to_array();
        let hi = [
            hi_raw[0].min(GRID[0] - 1),
            hi_raw[1].min(GRID[1] - 1),
            hi_raw[2].min(GRID[2] - 1),
        ];
        if lo[0] > hi[0] || lo[1] > hi[1] || lo[2] > hi[2] {
            continue;
        }
        out.push(PreparedSolid {
            voxel,
            lo,
            hi,
            extent,
            r2: radius * radius,
        });
    }
    out
}

fn accumulate_lamps_slab(
    prepared: &[PreparedLamp],
    cz: usize,
    energy: &mut [Vec4],
    direction: &mut [Vec4],
) {
    energy.fill(Vec4::ZERO);
    direction.fill(Vec4::ZERO);
    let z0 = (2 * cz) as u32;
    let z1 = z0 + 1;
    for l in prepared {
        if l.hi[2] < z0 || l.lo[2] > z1 {
            continue;
        }
        let zs = l.lo[2].max(z0);
        let ze = l.hi[2].min(z1);
        for z in zs..=ze {
            let dz = (l.voxel.z - z as f32) * SPACING;
            let dz2 = dz * dz;
            if dz2 >= l.r2 {
                continue;
            }
            let z_off = if z == z0 { 0 } else { FULL_SLICE };
            for y in l.lo[1]..=l.hi[1] {
                let dy = (l.voxel.y - y as f32) * SPACING;
                let dyz2 = dy * dy + dz2;
                if dyz2 >= l.r2 {
                    continue;
                }
                let rem = l.r2 - dyz2;
                let (x_lo, x_hi) = if rem.is_finite() && l.voxel.x.is_finite() {
                    let dx_vox = rem.sqrt() / SPACING + 1.0;
                    let a = (l.voxel.x - dx_vox).floor().max(l.lo[0] as f32) as u32;
                    let b = (l.voxel.x + dx_vox).ceil().max(0.0).min(l.hi[0] as f32) as u32;
                    (a.max(l.lo[0]), b.min(l.hi[0]))
                } else {
                    (l.lo[0], l.hi[0])
                };
                let row = z_off + y as usize * GRID[0] as usize;
                if !l.has_axis {
                    for x in x_lo..=x_hi {
                        let dx = (l.voxel.x - x as f32) * SPACING;
                        let to_source = vec3(dx, dy, dz);
                        let d2 = to_source.length_squared();
                        if d2 >= l.r2 {
                            continue;
                        }
                        let unit = to_source / (d2 + 0.008).sqrt();
                        let fade = 1. - d2 / l.r2;
                        let energy_here = l.intensity * (fade * fade / (d2 + l.core2));
                        let w = energy_here.dot(vec3(0.28, 0.61, 0.11));
                        let idx = row + x as usize;
                        energy[idx] += energy_here.extend(0.);
                        direction[idx] += unit.extend(1.) * w;
                    }
                } else {
                    for x in x_lo..=x_hi {
                        let dx = (l.voxel.x - x as f32) * SPACING;
                        let to_source = vec3(dx, dy, dz);
                        let d2 = to_source.length_squared();
                        if d2 >= l.r2 {
                            continue;
                        }
                        let unit = to_source / (d2 + 0.008).sqrt();
                        let cosine = -l.axis.dot(unit);
                        let facing = (cosine * 1.32 + 0.59).clamp(0., 1.);
                        let fade = 1. - d2 / l.r2;
                        let energy_here = l.intensity * (facing * fade * fade / (d2 + l.core2));
                        let w = energy_here.dot(vec3(0.28, 0.61, 0.11));
                        let idx = row + x as usize;
                        energy[idx] += energy_here.extend(0.);
                        direction[idx] += unit.extend(1.) * w;
                    }
                }
            }
        }
    }
}

#[inline]
fn downsample_slab(
    cz: usize,
    energy: &[Vec4],
    direction: &[Vec4],
    ce_slice: &mut [Vec4],
    cd_slice: &mut [Vec4],
) {
    if cz == 0 || cz + 1 >= COARSE[2] as usize {
        return;
    }
    let avg = |v: &[Vec4], a: usize| {
        let layer = |j: usize| v[j] + v[j + 1] + v[j + 2 * WIDTH] + v[j + 2 * WIDTH + 1];
        (layer(a) + layer(a + FULL_SLICE)) * 0.125
    };
    for cy in 1..ROWS - 1 {
        let row_c = cy * WIDTH;
        let row_f = 4 * cy * WIDTH;
        for cx in 1..WIDTH - 1 {
            let a = 2 * cx + row_f;
            ce_slice[row_c + cx] = avg(energy, a);
            cd_slice[row_c + cx] = avg(direction, a);
        }
    }
}

// Work in pairs of slices. Once downsampled, discard the full-resolution
// float grid and retain just packed colours and directions.
fn project_lamps(
    prepared: &[PreparedLamp],
    rgb_out: &mut [u32],
    n_out: &mut [u32],
) -> (Box<[Vec4]>, Box<[Vec4]>) {
    let mut coarse_energy = vec![Vec4::ZERO; COUNT];
    let mut coarse_dir = vec![Vec4::ZERO; COUNT];
    let slab_full = 2 * FULL_SLICE;

    rgb_out
        .par_chunks_mut(slab_full)
        .zip(n_out.par_chunks_mut(slab_full))
        .zip(coarse_energy.par_chunks_mut(SLICE))
        .zip(coarse_dir.par_chunks_mut(SLICE))
        .enumerate()
        .for_each_init(
            || (vec![Vec4::ZERO; slab_full], vec![Vec4::ZERO; slab_full]),
            |(energy, direction), (cz, (((rgb_slab, n_slab), ce_slice), cd_slice))| {
                accumulate_lamps_slab(prepared, cz, energy, direction);
                downsample_slab(cz, energy, direction, ce_slice, cd_slice);
                for i in 0..slab_full {
                    let c = energy[i].truncate();
                    let compressed = c / (Vec3::ONE + c);
                    rgb_slab[i] = (rgb_slab[i] & 0xff00_0000) | encode(compressed.extend(0.));
                    let d = direction[i];
                    let avg_dir = d.truncate() / d.w.max(0.001);
                    n_slab[i] = (n_slab[i] & 0xff00_0000)
                        | encode((avg_dir * 0.5 + Vec3::splat(0.5)).extend(0.));
                }
            },
        );
    (
        coarse_energy.into_boxed_slice(),
        coarse_dir.into_boxed_slice(),
    )
}
// Write the two contact distances into the high bytes in place.
fn project_solids(prepared: &[PreparedSolid], rgb_out: &mut [u32], n_out: &mut [u32]) {
    rgb_out
        .par_chunks_mut(FULL_SLICE)
        .zip(n_out.par_chunks_mut(FULL_SLICE))
        .enumerate()
        .for_each_init(
            || (vec![0.0_f32; FULL_SLICE], vec![0.0_f32; FULL_SLICE]),
            |(ao1, ao2), (z_usize, (rgb_slice, n_slice))| {
                ao1.fill(0.0);
                ao2.fill(0.0);
                let z = z_usize as u32;
                for s in prepared {
                    if z < s.lo[2] || z > s.hi[2] {
                        continue;
                    }
                    let dz = (s.voxel.z - z as f32) * SPACING;
                    let gz = (dz.abs() - s.extent.z).max(0.0);
                    let gz2 = gz * gz;
                    if gz2 >= s.r2 {
                        continue;
                    }
                    for y in s.lo[1]..=s.hi[1] {
                        let dy = (s.voxel.y - y as f32) * SPACING;
                        let gy = (dy.abs() - s.extent.y).max(0.0);
                        let gyz2 = gy * gy + gz2;
                        if gyz2 >= s.r2 {
                            continue;
                        }
                        let rem = s.r2 - gyz2;
                        let (x_lo, x_hi) = if rem.is_finite() && s.voxel.x.is_finite() {
                            let reach_vox = (s.extent.x + rem.sqrt()) / SPACING + 1.0;
                            let a = (s.voxel.x - reach_vox).floor().max(s.lo[0] as f32) as u32;
                            let b =
                                (s.voxel.x + reach_vox).ceil().max(0.0).min(s.hi[0] as f32) as u32;
                            (a.max(s.lo[0]), b.min(s.hi[0]))
                        } else {
                            (s.lo[0], s.hi[0])
                        };
                        let row = y as usize * GRID[0] as usize;
                        for x in x_lo..=x_hi {
                            let dx = (s.voxel.x - x as f32) * SPACING;
                            let gx = (dx.abs() - s.extent.x).max(0.0);
                            let gap = (gx * gx + gy * gy) + gz2;
                            if gap >= s.r2 {
                                continue;
                            }
                            let ao = 1. - gap / s.r2;
                            let v = ao * ao;
                            let idx = row + x as usize;
                            let prev = ao1[idx];
                            if v > ao2[idx] {
                                if v > prev {
                                    ao2[idx] = prev;
                                    ao1[idx] = v;
                                } else {
                                    ao2[idx] = v;
                                }
                            }
                        }
                    }
                }
                for i in 0..FULL_SLICE {
                    let a1 = encode_u8(ao1[i]) << 24;
                    let a2 = encode_u8(ao2[i]) << 24;
                    rgb_slice[i] = (rgb_slice[i] & 0x00ff_ffff) | a1;
                    n_slice[i] = (n_slice[i] & 0x00ff_ffff) | a2;
                }
            },
        );
}
// Reuse only the current lighting solution. This keeps one pair of fields
// per renderer and avoids uploading either level on an unrelated room edit.
type Image = [Box<[u32]>; 2];
#[derive(Default)]
struct Projection {
    lamps: Vec<PreparedLamp>,
    solids: Vec<PreparedSolid>,
    walls: Vec<Instance>,
    // Retain the coarse averages so a wall edit can rebake just the bounce.
    averages: (Box<[Vec4]>, Box<[Vec4]>),
    direct: Image,
    bounce: Image,
}

impl Projection {
    fn matches(
        &self,
        lamps: &[PreparedLamp],
        solids: &[PreparedSolid],
        walls: &[Instance],
    ) -> bool {
        !self.direct[0].is_empty()
            && self.lamps == lamps
            && self.solids == solids
            && bytemuck::cast_slice::<_, u8>(&self.walls) == bytemuck::cast_slice::<_, u8>(walls)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn update(&mut self, lamps: &[Lamp], solids: &[Solid], blocks: &[Instance]) -> [bool; 2] {
        let lamps = prepare_lamps(lamps);
        let solids = prepare_solids(solids);
        let walls: Vec<_> = blocks
            .iter()
            .filter(|b| qualifies_block(b).is_some())
            .copied()
            .collect();
        self.update_prepared(lamps, solids, walls)
    }

    fn update_prepared(
        &mut self,
        lamps: Vec<PreparedLamp>,
        solids: Vec<PreparedSolid>,
        walls: Vec<Instance>,
    ) -> [bool; 2] {
        let first = self.direct[0].is_empty();
        let relight = first || self.lamps != lamps;
        let contact = first || self.solids != solids;
        let bounce = relight
            || bytemuck::cast_slice::<_, u8>(&self.walls) != bytemuck::cast_slice::<_, u8>(&walls);
        if !contact && !bounce {
            return [false, false];
        }

        if first {
            self.direct = std::array::from_fn(|_| vec![0; CELLS].into_boxed_slice());
        }
        let [rgb, n] = &mut self.direct;
        // RGB and direction share their top bytes with the two contact
        // distances. The two projections preserve each other's channels.
        let (_, geometry) = rayon::join(
            || {
                if relight {
                    self.averages = project_lamps(&lamps, rgb, n);
                }
            },
            || {
                bounce.then(|| {
                    let surface = surfaces(&walls);
                    let sky = sky_access(&surface);
                    (surface, sky)
                })
            },
        );
        rayon::join(
            || {
                if contact {
                    project_solids(&solids, rgb, n);
                }
            },
            || {
                if let Some((surface, sky)) = geometry {
                    self.bounce =
                        diffuse_from_coarse(&surface, &sky, &self.averages.0, &self.averages.1);
                }
            },
        );
        self.lamps = lamps;
        self.solids = solids;
        self.walls = walls;
        [relight || contact, bounce]
    }
}

const MAX_CACHED_FIELDS: usize = 3;

/// Texture lifetime and upload history must match, including after resize.
pub(super) struct Fields {
    textures: [Texture; 2],
    projection: Projection,
    cached: VecDeque<Projection>,
}
impl Fields {
    pub(super) fn new(device: &Device) -> Self {
        Self {
            textures: std::array::from_fn(|_| texture(device)),
            projection: Projection::default(),
            cached: VecDeque::new(),
        }
    }
    pub(super) fn textures(&self) -> &[Texture; 2] {
        &self.textures
    }

    // Capture only the plain inputs. The room also owns thread-local assets.
    pub(super) fn prepare<'a>(
        &'a mut self,
        q: &'a Queue,
        venue: &'a Hotel,
    ) -> impl FnOnce() + Send + 'a {
        let lamps = &venue.lamps;
        let solids = &venue.solids;
        let blocks = venue
            .room
            .opaque
            .get(&Shape::Block)
            .map_or(&[][..], Vec::as_slice);
        move || self.bake(q, lamps, solids, blocks)
    }

    fn bake(&mut self, q: &Queue, lamps: &[Lamp], solids: &[Solid], blocks: &[Instance]) {
        let lamps = prepare_lamps(lamps);
        let solids = prepare_solids(solids);
        let walls: Vec<_> = blocks
            .iter()
            .filter(|b| qualifies_block(b).is_some())
            .copied()
            .collect();
        let [direct, bounce] = if self.projection.matches(&lamps, &solids, &walls) {
            [false, false]
        } else if let Some(pos) = self
            .cached
            .iter()
            .rposition(|p| p.matches(&lamps, &solids, &walls))
        {
            let hit = self.cached.remove(pos).unwrap();
            let prev = std::mem::replace(&mut self.projection, hit);
            if !prev.direct[0].is_empty() {
                if self.cached.len() >= MAX_CACHED_FIELDS {
                    self.cached.pop_front();
                }
                self.cached.push_back(prev);
            }
            [true, true]
        } else {
            let same_room = self.projection.direct[0].is_empty()
                || (!lamps.is_empty() && self.projection.lamps == lamps)
                || (!walls.is_empty()
                    && bytemuck::cast_slice::<_, u8>(&self.projection.walls)
                        == bytemuck::cast_slice::<_, u8>(&walls));
            if !same_room {
                let prev = std::mem::take(&mut self.projection);
                if self.cached.len() >= MAX_CACHED_FIELDS {
                    self.cached.pop_front();
                }
                self.cached.push_back(prev);
            }
            self.projection.update_prepared(lamps, solids, walls)
        };
        let p = &self.projection;
        for (level, dirty, data) in [(0, direct, &p.direct), (1, bounce, &p.bounce)] {
            if !dirty {
                continue;
            }
            for (atlas, values) in self.textures.iter().zip(data) {
                let mut dst = atlas.as_image_copy();
                dst.mip_level = level;
                let size = atlas.size().mip_level_size(level, TextureDimension::D3);
                q.write_texture(
                    dst,
                    bytemuck::cast_slice(values),
                    TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(4 * size.width),
                        rows_per_image: Some(size.height),
                    },
                    size,
                );
            }
        }
    }
}
#[cfg(test)]
mod tests;
