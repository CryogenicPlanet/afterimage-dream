//! A point cloud sampled on the rest surface of each costume, uploaded once.
//! Mesh vertices alone give the eyes a thousand times the density of the skirt.
//! Weight triangles by area and interpolate the four strongest bone influences.
//! Any prefix is usable as a lower detail level, including for reflected views.
use crate::{
    geometry::hash,
    wardrobe::{PALETTE, Part, SkinVertex},
};
use glam::Vec3;

pub const N: u32 = 12288;

pub fn cloud(vertices: &[SkinVertex], indices: &[u16], parts: &[Part]) -> Vec<SkinVertex> {
    let mut area = 0.;
    let mut triangles = Vec::with_capacity(indices.len() / 3);
    let mut offset = 0;
    for p in parts {
        let end = offset + p.indices;
        let density = match p.kind.as_str() {
            "eye" | "brow" | "lash" => 0.,
            "skin" => 0.46,
            "hair" => 0.84,
            _ => 1.,
        };
        // Gowns carry sequins, which glitter without any help from the dream.
        let sewn = match p.kind.as_str() {
            "bridal" => 2.,
            "dress" => 1.4,
            _ => density,
        };
        for &corners in indices[offset..end].as_chunks::<3>().0 {
            let [a, b, c] = corners.map(|i| Vec3::from(vertices[i as usize].pos));
            let mass = (b - a).cross(c - a).length() * density;
            if mass > 1e-10 {
                area += mass;
                triangles.push((area, corners, sewn));
            }
        }
        offset = end;
    }
    if triangles.is_empty() {
        return vec![];
    }
    (0..N as usize)
        .map(|i| {
            // Low discrepancy across both the surface and the LOD boundaries.
            let a = ((i as f64 * 0.618_033_988_749_894_9 + 0.5).fract() as f32) * area;
            let (_, corners, sewn) =
                triangles[triangles.partition_point(|tri| tri.0 < a).min(triangles.len() - 1)];
            let x = hash(3 * i).sqrt();
            let y = hash(3 * i + 1);
            let bc = [1. - x, x * (1. - y), x * y];
            let mut pos = Vec3::ZERO;
            let mut normal = Vec3::ZERO;
            let mut w = [0_f32; PALETTE];
            for (idx, l) in corners.into_iter().zip(bc) {
                let v = vertices[idx as usize];
                pos += Vec3::from(v.pos) * l;
                normal += Vec3::from(v.normal) * l;
                for (j, part) in v.joints.into_iter().zip(v.weights) {
                    w[j as usize] += part * l;
                }
            }
            let mut weights = [0.; 4];
            let mut joints = [0; 4];
            for (j, weight) in w.into_iter().enumerate() {
                if weight <= weights[3] {
                    continue;
                }
                let mut slot = 3;
                while slot > 0 && weights[slot - 1] < weight {
                    weights[slot] = weights[slot - 1];
                    joints[slot] = joints[slot - 1];
                    slot -= 1;
                }
                weights[slot] = weight;
                joints[slot] = j as u8;
            }
            let sum = weights.iter().sum::<f32>();
            SkinVertex {
                pos: pos.into(),
                normal: normal.normalize_or(Vec3::Y).into(),
                uv: [hash(3 * i + 2), sewn],
                weights: weights.map(|w| w / sum),
                joints,
                open: [0; 4],
            }
        })
        .collect()
}

/// Every sample once for each corner of its triangle. Drawn as three-vertex
/// instances, they take the GPU nearly twice as long.
pub fn corners(cloud: &[SkinVertex]) -> Vec<SkinVertex> {
    cloud.iter().flat_map(|&p| [p; 3]).collect()
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn samples_follow_surface_area_and_preserve_skinning() {
        let v = std::array::from_fn::<_, 6, _>(|i| SkinVertex {
            pos: [
                [0., 0., 0.],
                [3., 0., 0.],
                [0., 1., 0.],
                [4., 0., 0.],
                [5., 0., 0.],
                [4., 1., 0.],
            ][i],
            normal: Vec3::Z.into(),
            uv: [0.; 2],
            weights: [0.45, 0.33, 0.12, 0.1],
            joints: [0, 1, 2, 3].map(|j| 4 * i as u8 + j),
            open: [0; 4],
        });
        let part = Part {
            kind: "coat".into(),
            indices: 6,
            albedo: String::new(),
            normal: None,
        };
        let c = cloud(&v, &[0, 1, 2, 3, 4, 5], &[part]);
        assert_eq!(c.len(), N as usize);
        for n in [256, 1024, N as usize] {
            assert!(
                c[..n]
                    .iter()
                    .filter(|p| p.pos[0] >= 4.)
                    .count()
                    .abs_diff(n / 4)
                    < 4
            );
        }
        for p in c {
            assert!((p.weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
            assert!(p.weights.is_sorted_by(|a, b| a >= b));
            assert!(p.joints.iter().all(|&j| (j >= 12) == (p.pos[0] >= 4.)));
        }
    }
}
