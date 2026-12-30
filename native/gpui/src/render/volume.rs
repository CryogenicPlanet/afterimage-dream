//! Every venue bakes a small, directional field from its actual fittings.
//! Encoded in two filterable textures so sampling it on fabric, skin and air
//! costs the same with a hundred sconces as with one. Only edited rooms rebake.
use crate::{hotel::Hotel, stage::Lamp};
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
        mip_level_count: 1,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}
fn volume(center: Vec3, radius: Vec3, mut f: impl FnMut(usize, Vec3)) {
    let voxel = (center - ORIGIN) / SPACING - Vec3::splat(0.5);
    let (lo, hi) = (
        (voxel - radius / SPACING).floor().as_uvec3().to_array(),
        (voxel + radius / SPACING).ceil().as_uvec3().to_array(),
    );
    for z in lo[2]..=hi[2].min(GRID[2] - 1) {
        for y in lo[1]..=hi[1].min(GRID[1] - 1) {
            let base = (z * GRID[1] + y) * GRID[0];
            for x in lo[0]..=hi[0].min(GRID[0] - 1) {
                let delta = (voxel - vec3(x as f32, y as f32, z as f32)) * SPACING;
                f((base + x) as usize, delta);
            }
        }
    }
}
fn project(lamps: &[Lamp], solids: &[crate::navigation::Solid]) -> (Vec<u32>, Vec<u32>) {
    let mut energy = vec![Vec4::ZERO; CELLS];
    let mut direction = vec![Vec4::ZERO; CELLS];
    for l in lamps {
        let r2 = l.radius * l.radius;
        volume(l.at, Vec3::splat(l.radius), |i, to_source| {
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
        });
    }
    // Local ambient occlusion. Sample on the air side of a surface in the
    // shader. Broad approximations keep the result stable over changing props.
    for s in solids {
        if s.size.y < 0.070 {
            continue;
        }
        let extent = s.size * 0.5;
        let radius = (s.size.max_element() * 0.45).clamp(0.42, 1.52);
        volume(s.center, extent + Vec3::splat(radius), |i, v| {
            let gap = (v.abs() - extent).max(Vec3::ZERO).length_squared();
            let ao = (1. - gap / (radius * radius)).max(0.);
            energy[i].w = energy[i].w.max(ao * ao);
        });
    }
    let encode = |c: Vec4| {
        let [r, g, b, a] = (c.clamp(Vec4::ZERO, Vec4::ONE) * 255. + Vec4::splat(0.5))
            .as_uvec4()
            .to_array();
        r | (g << 8) | (b << 16) | (a << 24)
    };
    let mut rgb = Vec::with_capacity(CELLS);
    let mut n = Vec::with_capacity(CELLS);
    for (e, d) in energy.into_iter().zip(direction) {
        let c = e.truncate();
        let compressed = c / (Vec3::ONE + c);
        rgb.push(encode(compressed.extend(e.w)));
        let avg = d.truncate() / d.w.max(0.001);
        n.push(encode((avg * 0.5 + Vec3::splat(0.5)).extend(1.)));
    }
    (rgb, n)
}
pub fn bake(q: &Queue, fields: &[Texture; 2], venue: &Hotel) {
    let (radiance, direction) = project(&venue.lamps, &venue.solids);
    for (atlas, data) in fields.iter().zip([radiance, direction]) {
        q.write_texture(
            atlas.as_image_copy(),
            bytemuck::cast_slice(&data),
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * GRID[0]),
                rows_per_image: Some(GRID[1]),
            },
            atlas.size(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let (data, _) = project(&[lamp], &[]);
        let at = |x: usize| data[80 + x + (10 + 56 * 32) * 160] & 255;
        assert!(at(0) > at(2) && at(2) > at(5));
        assert_eq!(data[76 + (10 + 56 * 32) * 160] & 255, 0);
        assert_eq!(at(7), 0);
        volume(Vec3::splat(-80.), Vec3::ONE, |_, d| {
            assert!(d.length() > 1.)
        });
        volume(Vec3::splat(80.), Vec3::ONE, |_, _| {
            panic!("off-grid sample")
        });
    }
}
