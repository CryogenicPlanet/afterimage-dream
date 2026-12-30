//! Trace terrain visibility on edit. The sun can move every frame without
//! re-tracing the watershed. Use the rendered triangles, including valleys
//! outside the shadow map. No extra GPU buffers or per-frame ray traversal.
use crate::geometry::Vertex;
use rayon::prelude::*;

const RAYS: usize = 16;
const RUN: [f32; 16] = [
    1.35, 2.35, 3.85, 5.9, 8.5, 12., 17., 24., 34., 48., 68., 98., 141., 203., 292., 420.,
];

#[derive(Clone, Copy)]
struct Hit {
    at: u32,
    t: f32,
}

// The lattice opens up in the distance. Share the inverse mappings across
// each row and column instead of looking for a new triangle at every step.
fn taps(axis: &[f32], delta: f32) -> Vec<Hit> {
    let mut i = 0;
    axis.iter()
        .map(|&x| {
            let q = x + delta;
            while i + 2 < axis.len() && axis[i + 1] < q {
                i += 1;
            }
            Hit {
                at: i as u32,
                t: ((q - axis[i]) / (axis[i + 1] - axis[i])).clamp(0., 1.),
            }
        })
        .collect()
}

pub(in crate::render) fn trace(grid: &mut [Vertex]) {
    let side = grid.len().isqrt();
    assert!(side >= 2 && side * side == grid.len());
    let axis: Vec<f32> = grid[..side].iter().map(|v| v.position[0]).collect();
    let height: Vec<f32> = grid.iter().map(|v| v.position[1]).collect();
    let rays: Vec<_> = (0..RAYS)
        .map(|k| {
            let (z, x) = (std::f32::consts::TAU * k as f32 / RAYS as f32).sin_cos();
            RUN.map(|r| (taps(&axis, r * x), taps(&axis, r * z), r.recip()))
        })
        .collect();
    grid.par_chunks_mut(side).enumerate().for_each_init(
        || (vec![0_f32; side], vec![0_f32; side], vec![[0_u32; 6]; side]),
        |(horizon, shade, packed), (j, row)| {
            shade.fill(0.);
            packed.fill([0; 6]);
            let row_h = &height[j * side..][..side];
            for (k, ray) in rays.iter().enumerate() {
                horizon.fill(0.);
                for (columns, rows, reciprocal) in ray {
                    let z = rows[j];
                    let base = z.at as usize * side;
                    let (slab0, slab1) = height[base..][..side * 2].split_at(side);
                    let zt = z.t;
                    if zt == 0. || zt == 1. {
                        let slab = if zt == 0. { slab0 } else { slab1 };
                        for ((&x, &h0), hor) in columns.iter().zip(row_h).zip(horizon.iter_mut()) {
                            let a = x.at as usize;
                            let xt = x.t;
                            let h = slab[a] * (1. - xt) + slab[a + 1] * xt;
                            let slope = (h - h0 - 0.16) * reciprocal;
                            *hor = hor.max(slope);
                        }
                    } else {
                        let one_minus_zt = 1. - zt;
                        for ((&x, &h0), hor) in columns.iter().zip(row_h).zip(horizon.iter_mut()) {
                            let a = x.at as usize;
                            let xt = x.t;
                            let h = if xt > zt {
                                slab0[a] * (1. - xt) + slab1[a + 1] * zt + slab0[a + 1] * (xt - zt)
                            } else {
                                slab0[a] * one_minus_zt + slab1[a + 1] * xt + slab1[a] * (zt - xt)
                            };
                            let slope = (h - h0 - 0.16) * reciprocal;
                            *hor = hor.max(slope);
                        }
                    }
                }
                let channel = k / 3;
                let shift = (k % 3) * 8;
                // Three unsigned bytes per float are represented exactly.
                // Land has a constant instance paint, so both vertex slots
                // are free. The vertex shader unpacks before interpolation.
                for ((&m, s), p) in horizon.iter().zip(shade.iter_mut()).zip(packed.iter_mut()) {
                    let sine = m / (1. + m * m).sqrt();
                    *s += sine * sine;
                    p[channel] |= ((sine * 255.).round() as u32) << shift;
                }
            }
            for ((v, &s), p) in row.iter_mut().zip(shade.iter()).zip(packed.iter()) {
                v.tint = [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32];
                v.params = [p[4] as f32, p[5] as f32, 1. - s / RAYS as f32, 0.];
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_low_eastern_sun_is_hidden_by_the_eastern_ridge_only() {
        let mut grid: Vec<Vertex> = (0..41 * 41)
            .map(|i| Vertex {
                position: [(i % 41) as f32, 0., (i / 41) as f32],
                ..bytemuck::Zeroable::zeroed()
            })
            .collect();
        let center = 20 * 41 + 20;
        trace(&mut grid);
        assert_eq!(grid[center].params[2], 1.);
        assert_eq!(grid[center].tint, [0.; 4]);
        for v in &mut grid {
            let [x, _, z] = v.position;
            if (27. ..=30.).contains(&x) && (z - 20.).abs() < 8. {
                v.position[1] = 7.;
            }
        }
        trace(&mut grid);
        let v = &grid[center];
        assert!(v.params[2] < 0.96);
        assert!((v.tint[0] as u32 & 255) > 145);
        assert_eq!((v.tint[2] as u32 >> 16) & 255, 0);
    }

    fn reference_trace(grid: &mut [Vertex]) {
        let side = grid.len().isqrt();
        let axis: Vec<_> = grid[..side].iter().map(|v| v.position[0]).collect();
        let height: Vec<_> = grid.iter().map(|v| v.position[1]).collect();
        let rays: Vec<_> = (0..RAYS)
            .map(|k| {
                let (z, x) = (std::f32::consts::TAU * k as f32 / RAYS as f32).sin_cos();
                RUN.map(|r| (taps(&axis, r * x), taps(&axis, r * z), r.recip()))
            })
            .collect();
        for (j, row) in grid.chunks_mut(side).enumerate() {
            let mut horizon = vec![0_f32; side];
            let mut shade = vec![0_f32; side];
            for (k, ray) in rays.iter().enumerate() {
                horizon.fill(0.);
                for (columns, rows, reciprocal) in ray {
                    let z = rows[j];
                    let slab = &height[z.at as usize * side..][..side * 2];
                    for (i, x) in columns.iter().enumerate() {
                        let a = x.at as usize;
                        let h = slab[a] * (1. - x.t.max(z.t))
                            + slab[a + side + 1] * x.t.min(z.t)
                            + if x.t > z.t {
                                slab[a + 1] * (x.t - z.t)
                            } else {
                                slab[a + side] * (z.t - x.t)
                            };
                        let slope = (h - height[j * side + i] - 0.16) * reciprocal;
                        horizon[i] = horizon[i].max(slope);
                    }
                }
                for (i, v) in row.iter_mut().enumerate() {
                    let m = horizon[i];
                    let sine = m / (1. + m * m).sqrt();
                    shade[i] += sine * sine;
                    if k == 0 {
                        v.tint = [0.; 4];
                        v.params = [0.; 4];
                    }
                    let channel = k / 3;
                    let slot = if channel < 4 {
                        &mut v.tint[channel]
                    } else {
                        &mut v.params[channel - 4]
                    };
                    *slot += (((sine * 255.).round() as u32) << ((k % 3) * 8)) as f32;
                }
            }
            for (i, v) in row.iter_mut().enumerate() {
                v.params[2] = 1. - shade[i] / RAYS as f32;
            }
        }
    }

    #[test]
    fn fast_trace_matches_reference_bit_for_bit() {
        use crate::geometry::{Batch, Mesh, Paint, Shape};
        use dream_scenery::vista::{Landscape, Site, generate};
        use glam::{Mat4, vec2};

        let site = Site::new(vec2(0., 0.), vec2(22., 14.), 11.85);
        let recipe = Landscape::default();
        let vista = generate(613998, site, &recipe).unwrap();
        let (land, _) = vista.panorama(613998, &recipe);
        let mut batch = Batch::default();
        batch.painted(
            land,
            Mat4::IDENTITY,
            Paint::new(recipe.ground, 1., 0., 0., 35.),
        );
        let mesh = Mesh::make(Shape::Craft(0, false), &batch);

        let mut want = mesh.vertices.clone();
        reference_trace(&mut want);
        let mut got = mesh.vertices.clone();
        trace(&mut got);
        for (i, (e, a)) in want.iter().zip(&got).enumerate() {
            assert_eq!(e.tint.map(f32::to_bits), a.tint.map(f32::to_bits), "tint {i}");
            assert_eq!(
                e.params.map(f32::to_bits),
                a.params.map(f32::to_bits),
                "params {i}"
            );
        }

        // Perturbing a vertex must immediately change output (no stale state).
        let side = got.len().isqrt();
        let center = (side / 2) * side + side / 2;
        let mut nudged = mesh.vertices.clone();
        nudged[center].position[1] += 12.;
        let mut nudged_want = nudged.clone();
        reference_trace(&mut nudged_want);
        trace(&mut nudged);
        assert_ne!(
            nudged[center].params[2].to_bits(),
            got[center].params[2].to_bits()
        );
        for (i, (e, a)) in nudged_want.iter().zip(&nudged).enumerate() {
            assert_eq!(
                e.tint.map(f32::to_bits),
                a.tint.map(f32::to_bits),
                "nudged tint {i}"
            );
            assert_eq!(
                e.params.map(f32::to_bits),
                a.params.map(f32::to_bits),
                "nudged params {i}"
            );
        }
    }
}
