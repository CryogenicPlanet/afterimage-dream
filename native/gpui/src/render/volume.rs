//! Every venue bakes a small, directional field from its actual fittings.
//! Encoded in two filterable textures so sampling it on fabric, skin and air
//! costs the same with a hundred sconces as with one. Only edited rooms rebake.
use crate::{
    geometry::{Instance, Shape},
    hotel::Hotel,
    stage::Lamp,
};
use glam::{Vec3, Vec4, vec3};
use wgpu::{
    Device, Extent3d, Queue, TexelCopyBufferLayout, Texture, TextureDescriptor, TextureDimension,
    TextureFormat, TextureUsages,
};

const GRID: [u32; 3] = [160, 32, 112];
const ORIGIN: Vec3 = vec3(-25.6, -1., -17.92);
const SPACING: f32 = 0.32;
const CELLS: usize = 160 * 32 * 112;

pub fn texture(device: &Device) -> Texture {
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

fn surfaces(blocks: &[Instance]) -> Vec<Vec4> {
    let mut surface = vec![Vec4::ZERO; COUNT];
    for b in blocks {
        let m = b.transform;
        let axes = [
            m.x_axis.truncate(),
            m.y_axis.truncate(),
            m.z_axis.truncate(),
        ];
        let size = Vec3::from_array(axes.map(Vec3::length));
        if b.motion != [0.; 4]
            || size.min_element() < 0.04
            || size.cmpgt(Vec3::splat(0.55)).bitmask().count_ones() < 2
        {
            continue;
        }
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

    surface
}

// Compute how much of the sky reaches the floor through openings. Spread
// each overhead sample over a widening cone as it travels downwards.
fn sky_access(surface: &[Vec4]) -> Vec<f32> {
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
    visibility
}

// Store the room and the sky separately. Power and daylight can change
// without re-projecting any lamps or touching the scene's geometry.
fn diffuse(blocks: &[Instance], energy: &[Vec4], direction: &[Vec4]) -> [Vec<u32>; 2] {
    let surface = surfaces(blocks);
    let sky_access = sky_access(&surface);
    let mut source = vec![[Vec4::ZERO; 2]; COUNT];
    let mut cells = Vec::with_capacity(COUNT);
    for z in 1..COARSE[2] as usize - 1 {
        for y in 1..ROWS - 1 {
            for x in 1..WIDTH - 1 {
                let i = z * SLICE + y * WIDTH + x;
                if surface[i].w != 0. {
                    continue;
                }
                cells.push(i);
                let neighbours = [i - 1, i + 1, i - WIDTH, i + WIDTH, i - SLICE, i + SLICE];
                if neighbours.iter().all(|&j| surface[j].w == 0.) {
                    continue;
                }
                // Average the eight full-resolution probes on the air
                // side. Only faces exposed to this cell return energy.
                let a = 2 * x + 4 * y * WIDTH + 8 * z * SLICE;
                let avg = |v: &[Vec4]| {
                    let layer =
                        |j: usize| v[j] + v[j + 1] + v[j + 2 * WIDTH] + v[j + 2 * WIDTH + 1];
                    (layer(a) + layer(a + 4 * SLICE)) * 0.125
                };
                let light = avg(energy).truncate();
                let d = avg(direction);
                let incoming = d.truncate() / d.w.max(0.001);
                let normals = [
                    Vec3::X,
                    Vec3::NEG_X,
                    Vec3::Y,
                    Vec3::NEG_Y,
                    Vec3::Z,
                    Vec3::NEG_Z,
                ];
                for (j, n) in neighbours.into_iter().zip(normals) {
                    if surface[j].w == 0. {
                        continue;
                    }
                    let albedo = surface[j].truncate();
                    let e = light * (0.28 + 0.72 * incoming.dot(n)).max(0.);
                    // Include the stage's ambient and overhead key. Limit
                    // geometric spill from a probe right next to a bulb.
                    let key = vec3(-0.41, 1., 0.28).normalize().dot(n).max(0.);
                    let ambient = vec3(0.051, 0.049, 0.113) * (0.81 + 0.36 * n.y)
                        + vec3(0.23, 0.16, 0.12) * key;
                    let lamp = e / (1. + 0.32 * e.max_element()) + ambient;
                    let sky = vec3(0.69, 0.85, 1.)
                        * ((0.45 + n.y * 0.41) * (0.14 + 0.86 * sky_access[i]));
                    let lit = albedo * lamp * (1. / 6.);
                    let sun = albedo * sky * (1. / 6.);
                    // Keep the relative contributions of the three face axes
                    // beside the colour. The third weight is implicit.
                    let weight = (lit + sun).element_sum();
                    source[i][0] += lit.extend(n.x.abs() * weight);
                    source[i][1] += sun.extend(n.z.abs() * weight);
                }
            }
        }
    }
    // A damped six-face stencil broadens the return into the air. Never
    // update solid voxels, even if one side is intensely illuminated.
    let mut flux = source.clone();
    let mut next = vec![[Vec4::ZERO; 2]; COUNT];
    for _ in 0..10 {
        for &i in &cells {
            for k in 0..2 {
                let sum = flux[i - 1][k]
                    + flux[i + 1][k]
                    + flux[i - WIDTH][k]
                    + flux[i + WIDTH][k]
                    + flux[i - SLICE][k]
                    + flux[i + SLICE][k];
                next[i][k] = source[i][k] + sum * (0.88 / 6.);
            }
        }
        std::mem::swap(&mut flux, &mut next);
    }
    // Square-root encoding preserves dim coloured bounces in RGBA8.
    let mut lamps = Vec::with_capacity(COUNT);
    let mut sky = Vec::with_capacity(COUNT);
    for [a, s] in flux {
        let total = (a + s).truncate().element_sum().max(0.00001);
        lamps.push(encode(a.map(f32::sqrt).with_w(a.w / total)));
        sky.push(encode(s.map(f32::sqrt).with_w(s.w / total)));
    }
    [lamps, sky]
}

fn encode(c: Vec4) -> u32 {
    let [r, g, b, a] = (c.clamp(Vec4::ZERO, Vec4::ONE) * 255. + Vec4::splat(0.5))
        .as_uvec4()
        .to_array();
    r | (g << 8) | (b << 16) | (a << 24)
}
fn project(
    lamps: &[Lamp],
    solids: &[crate::navigation::Solid],
    blocks: &[Instance],
) -> [[Vec<u32>; 2]; 2] {
    let mut energy = vec![Vec4::ZERO; CELLS];
    let mut direction = vec![Vec4::ZERO; CELLS];
    for l in lamps {
        let r2 = l.radius * l.radius;
        visit(
            GRID,
            SPACING,
            l.at,
            Vec3::splat(l.radius),
            |i, to_source| {
                let d2 = to_source.length_squared();
                if d2 >= r2 {
                    return;
                }
                let unit = to_source / (d2 + 0.008).sqrt();
                let facing = if l.axis == Vec3::ZERO {
                    1.
                } else {
                    let cosine = -l.axis.dot(unit);
                    (cosine * 1.32 + 0.59).clamp(0., 1.)
                };
                let fade = 1. - d2 / r2;
                let energy_here = l.intensity * (facing * fade * fade / (d2 + l.core * l.core));
                let w = energy_here.dot(vec3(0.28, 0.61, 0.11));
                energy[i] += energy_here.extend(0.);
                direction[i] += unit.extend(1.) * w;
            },
        );
    }
    // Local ambient occlusion. Sample on the air side of a surface in the
    // shader. Broad approximations keep the result stable over changing props.
    // Hold the second largest contribution separately. The shader can
    // distinguish a crease from a plane sampling its own collider.
    let mut contact = vec![0_f32; CELLS];
    for s in solids {
        if s.size.y < 0.070 {
            continue;
        }
        let extent = s.size * 0.5;
        let radius = (s.size.max_element() * 0.45).clamp(0.42, 1.52);
        visit(
            GRID,
            SPACING,
            s.center,
            extent + Vec3::splat(radius),
            |i, v| {
                let gap = (v.abs() - extent).max(Vec3::ZERO).length_squared();
                let ao = (1. - gap / (radius * radius)).max(0.);
                contact[i] = contact[i].max(energy[i].w.min(ao * ao));
                energy[i].w = energy[i].w.max(ao * ao);
            },
        );
    }
    let bounce = diffuse(blocks, &energy, &direction);
    let mut rgb = Vec::with_capacity(CELLS);
    let mut n = Vec::with_capacity(CELLS);
    for ((e, d), near) in energy.into_iter().zip(direction).zip(contact) {
        let c = e.truncate();
        let compressed = c / (Vec3::ONE + c);
        rgb.push(encode(compressed.extend(e.w)));
        let avg = d.truncate() / d.w.max(0.001);
        n.push(encode((avg * 0.5 + Vec3::splat(0.5)).extend(near)));
    }
    [[rgb, n], bounce]
}
pub fn bake(q: &Queue, fields: &[Texture; 2], venue: &Hotel) {
    let blocks = venue
        .room
        .opaque
        .get(&Shape::Block)
        .map_or(&[][..], Vec::as_slice);
    let levels = project(&venue.lamps, &venue.solids, blocks);
    for (level, data) in levels.into_iter().enumerate() {
        for (atlas, values) in fields.iter().zip(data) {
            let mut dst = atlas.as_image_copy();
            dst.mip_level = level as u32;
            let size = atlas
                .size()
                .mip_level_size(dst.mip_level, TextureDimension::D3);
            q.write_texture(
                dst,
                bytemuck::cast_slice(&values),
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paint_bounces_through_air_but_stops_at_a_partition() {
        use crate::geometry::{Batch, Paint};
        let mut room = Batch::default();
        room.block(
            vec3(-1.6, -0.04, 0.),
            vec3(2.56, 0.1, 8.),
            Paint::plain(0xff0000),
        );
        let sample = |room: &Batch| {
            let [[_, _], [lamp, sky]] = project(&[], &[], &room.opaque[&Shape::Block]);
            assert_eq!(lamp.len(), COUNT);
            assert_eq!(sky.len(), COUNT);
            let probe = |x: usize| x + 3 * WIDTH + 28 * SLICE;
            assert_eq!(lamp[probe(38)] & 0xffff00, 0);
            assert!(lamp[probe(38)] & 255 > 0);
            sky[probe(41)] & 255
        };
        let open = sample(&room);
        room.block(vec3(0., 2.5, 0.), vec3(0.32, 6., 16.), Paint::plain(0));
        assert!(open > 0 && sample(&room) == 0);
    }
    #[test]
    fn contact_measures_the_second_nearest_solid() {
        use crate::navigation::Solid;
        let wall = Solid::base(0., 0., 0.32, 4., 6.);
        let end = Solid::base(0., 0., 6., 4., 0.32);
        let [[_, one], _] = project(&[], &[wall], &[]);
        let [[_, two], _] = project(&[], &[wall, end], &[]);
        let at = 80 + (8 + 56 * 32) * 160;
        assert_eq!(one[at] >> 24, 0);
        assert!(two[at] >> 24 > 240);
        assert_eq!(two[at + 6 * 160 * 32] >> 24, 0);
    }
    #[test]
    fn emitting_face_and_bounds() {
        let pos = vec3(0., 2.2, 0.);
        let lamp = Lamp {
            at: pos,
            intensity: Vec3::ONE,
            axis: Vec3::X,
            radius: 2.,
            core: 0.5,
        };
        let [[data, _], _] = project(&[lamp], &[], &[]);
        let at = |x: usize| data[80 + x + (10 + 56 * 32) * 160] & 255;
        assert!(at(0) > at(2) && at(2) > at(5));
        assert_eq!(data[76 + (10 + 56 * 32) * 160] & 255, 0);
        assert_eq!(at(7), 0);
        visit(GRID, SPACING, Vec3::splat(-80.), Vec3::ONE, |_, d| {
            assert!(d.length() > 1.)
        });
        visit(GRID, SPACING, Vec3::splat(80.), Vec3::ONE, |_, _| {
            panic!("off-grid sample")
        });
    }
}
