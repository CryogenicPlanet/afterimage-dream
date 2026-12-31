//! A river can face the camera, run overhead or live behind a wall in
//! another reflection. A single flat mirror cannot see all three. Cache
//! columns in the original terrain chart, so reflected rays can still find
//! the quays, hollows under bridges, windows and lights after a fold.
//! No per-frame rasterisation. Keep the exact planar pass on level water.
use super::*;
use glam::{Vec2, Vec3Swizzles};

const SIDE: usize = 384; // two thirds of a metre per column, centred at the origin
const BINS: usize = 64; // four metres per local light cluster
const CAP: usize = 32;
const LAMPS: usize = 512;
const REACH: f32 = 14.; // of a lantern on walls and paving, the root of LAMP_REACH
const GLINT: f32 = 18.; // and on the river
const CELLS: usize = SIDE * SIDE;
const FIRST: usize = CELLS + LAMPS * 2;
const STREAM: usize = FIRST + BINS * BINS * (CAP / 4);
const COUNT: usize = STREAM + vista::CURRENT_SIDE * vista::CURRENT_SIDE;
const EXTENT: f32 = 128.;

pub(in crate::render) fn buffer(d: &gpu::Device) -> gpu::Buffer {
    storage(
        d,
        "Watershed reflections",
        Use::STORAGE,
        ((COUNT + 1 + crate::outdoors::WAKE_SIDE.pow(2)) * 16) as u64,
    )
}

pub(in crate::render) fn disturbance(
    q: &gpu::Queue,
    table: &gpu::Buffer,
    wake: Option<&[[f32; 4]]>,
) {
    let header = [[0f32; 4]];
    q.write_buffer(
        table,
        (COUNT * 16) as u64,
        cast_slice(wake.unwrap_or(&header)),
    );
}

fn bounds<const N: usize>(p: Vec2, e: Vec2) -> [std::ops::Range<usize>; 2] {
    let at = |v: Vec2| (v + EXTENT) * (N as f32 / (2. * EXTENT));
    let lo = at(p - e).floor().clamp(Vec2::ZERO, Vec2::splat(N as f32));
    let hi = at(p + e).ceil().clamp(Vec2::ZERO, Vec2::splat(N as f32));
    std::array::from_fn(|i| lo[i] as usize..hi[i] as usize)
}

/// References to the lamps that reach each tile, given where they turn and how
/// far out. The ones that light its walls and paving come first. The rest only
/// glint on the river: they are negative, and the town stops at the first.
fn cluster(lamps: &[(Vec2, f32)], bins: &mut [[f32; 4]]) {
    let side = 2. * EXTENT / BINS as f32;
    let mut sizes = vec![0; BINS * BINS];
    for (from, to, sign) in [(f32::MIN, REACH, 1.), (REACH, GLINT, -1.)] {
        for (i, &(pivot, orbit)) in lamps.iter().enumerate() {
            let [xs, zs] = bounds::<BINS>(pivot, Vec2::splat(to + orbit));
            for z in zs {
                for x in xs.clone() {
                    let corner = Vec2::new(x as f32, z as f32) * side - EXTENT;
                    let gap = pivot.distance(pivot.clamp(corner, corner + side)) - orbit;
                    let n = &mut sizes[z * BINS + x];
                    // Zero ends the list.
                    if (from..to).contains(&gap) && *n < CAP {
                        bins[(z * BINS + x) * (CAP / 4) + *n / 4][*n % 4] = sign * (i + 1) as f32;
                        *n += 1;
                    }
                }
            }
        }
    }
}

pub(super) fn columns(vista: &vista::Vista) -> Vec<[f32; 4]> {
    let mut data = vec![[0.; 4]; COUNT];
    let (head, tail) = data.split_at_mut(STREAM);
    rayon::join(
        || {
            head[..CELLS]
                .par_chunks_mut(SIDE)
                .enumerate()
                .for_each(|(z, row)| {
                    let pz = (z as f32 + 0.5) * (2. * EXTENT / SIDE as f32) - EXTENT;
                    for (x, cell) in row.iter_mut().enumerate() {
                        let px = (x as f32 + 0.5) * (2. * EXTENT / SIDE as f32) - EXTENT;
                        cell[0] = vista.terrain(Vec2::new(px, pz)).map_or(-200., |v| v.0);
                    }
                });
            let mut lamps = Vec::new();
            for part in &vista.instances {
                let m = part.transform;
                let mut p = m.w_axis.truncate();
                if part.piece == Piece::Lantern && lamps.len() < LAMPS {
                    let i = CELLS + lamps.len() * 2;
                    // What is taller than a metre is a neon sign. It shines
                    // along its height, and its colour is negative.
                    let tube = if m.y_axis.length() > 1. { -1. } else { 1. };
                    head[i] = [p.x, p.y, p.z, tube * part.color as f32];
                    head[i + 1] = part.motion;
                    let [cx, cz, spin, _] = part.motion;
                    let pivot = if spin == 0. {
                        p.xz()
                    } else {
                        Vec2::new(cx, cz)
                    };
                    lamps.push((pivot, pivot.distance(p.xz())));
                    continue;
                }
                // An animated bridge may leave its base entirely. Never bake a
                // stationary reflection under its old position.
                if part.motion[2] != 0. || part.motion[3] != 0. {
                    continue;
                }
                let kind = match part.piece {
                    Piece::Stone | Piece::Cedar { .. } | Piece::Deck => 1.,
                    Piece::Wall { .. } => 2.,
                    Piece::Glass { .. } => 3.,
                    Piece::Pine(_) | Piece::Broadleaf(_) => 4.,
                    _ => continue,
                };
                let mut size = (m.x_axis.abs() + m.y_axis.abs() + m.z_axis.abs()).truncate() * 0.5;
                if kind == 4. {
                    p += m.y_axis.truncate() * 0.62;
                    size.y *= 0.66;
                    size.x *= 1.3;
                    size.z *= 1.3;
                }
                let [xs, zs] = bounds::<SIDE>(p.xz(), size.xz());
                for z in zs {
                    for x in xs.clone() {
                        let c = &mut head[z * SIDE + x];
                        let (lo, hi) = (p.y - size.y, p.y + size.y);
                        if c[3] == 0. || hi > c[2] {
                            *c = [c[0], lo, hi, kind];
                        } else if kind == 1. && c[3] == 1. {
                            c[1] = c[1].min(lo);
                        }
                    }
                }
            }
            cluster(&lamps, &mut head[FIRST..]);
        },
        || {
            if !vista.water.parts.is_empty() {
                tail.copy_from_slice(vista.current().cells());
            }
        },
    );
    data
}

pub(super) fn upload(q: &gpu::Queue, table: &gpu::Buffer, cols: &[[f32; 4]]) {
    q.write_buffer(table, 0, cast_slice(cols));
}

#[cfg(test)]
mod tests {
    use super::*;
    use dream_scenery::vista::{Landscape, Site, generate};

    fn sequential_columns(vista: &vista::Vista) -> Vec<[f32; 4]> {
        let mut data = vec![[0.; 4]; COUNT];
        for (id, cell) in data[..CELLS].iter_mut().enumerate() {
            let center = Vec2::new((id % SIDE) as f32, (id / SIDE) as f32);
            let p = (center + 0.5) * (2. * EXTENT / SIDE as f32) - EXTENT;
            cell[0] = vista.terrain(p).map_or(-200., |v| v.0);
        }
        let mut lamps = Vec::new();
        for part in &vista.instances {
            let m = part.transform;
            let mut p = m.w_axis.truncate();
            if part.piece == Piece::Lantern && lamps.len() < LAMPS {
                let i = CELLS + lamps.len() * 2;
                let tube = m.y_axis.length() > 1.;
                data[i] = [
                    p.x,
                    p.y,
                    p.z,
                    if tube { -1. } else { 1. } * part.color as f32,
                ];
                data[i + 1] = part.motion;
                let [cx, cz, spin, _] = part.motion;
                let pivot = if spin == 0. {
                    p.xz()
                } else {
                    Vec2::new(cx, cz)
                };
                lamps.push((pivot, pivot.distance(p.xz())));
                continue;
            }
            if part.motion[2] != 0. || part.motion[3] != 0. {
                continue;
            }
            let kind = match part.piece {
                Piece::Stone | Piece::Cedar { .. } | Piece::Deck => 1.,
                Piece::Wall { .. } => 2.,
                Piece::Glass { .. } => 3.,
                Piece::Pine(_) | Piece::Broadleaf(_) => 4.,
                _ => continue,
            };
            let mut size = (m.x_axis.abs() + m.y_axis.abs() + m.z_axis.abs()).truncate() * 0.5;
            if kind == 4. {
                p += m.y_axis.truncate() * 0.62;
                size.y *= 0.66;
                size.x *= 1.3;
                size.z *= 1.3;
            }
            let [xs, zs] = bounds::<SIDE>(p.xz(), size.xz());
            for z in zs {
                for x in xs.clone() {
                    let c = &mut data[z * SIDE + x];
                    let (lo, hi) = (p.y - size.y, p.y + size.y);
                    if c[3] == 0. || hi > c[2] {
                        *c = [c[0], lo, hi, kind];
                    } else if kind == 1. && c[3] == 1. {
                        c[1] = c[1].min(lo);
                    }
                }
            }
        }
        for tile in 0..BINS * BINS {
            let middle = (Vec2::new((tile % BINS) as f32, (tile / BINS) as f32) + 0.5) * 4. - 128.;
            let gap = |&(pivot, orbit): &(Vec2, f32)| {
                ((pivot - middle).abs() - 2.).max(Vec2::ZERO).length() - orbit
            };
            let near = (1..).zip(&lamps).filter(|(_, l)| gap(l) < 14.);
            let far = (1..)
                .zip(&lamps)
                .filter(|(_, l)| (14. ..18.).contains(&gap(l)));
            let ids = near.map(|(i, _)| i).chain(far.map(|(i, _)| -i));
            for (n, id) in ids.take(CAP).enumerate() {
                data[FIRST + tile * (CAP / 4) + n / 4][n % 4] = id as f32;
            }
        }
        if !vista.water.parts.is_empty() {
            data[STREAM..].copy_from_slice(vista.current().cells());
        }
        data
    }

    #[test]
    fn parallel_columns_match_sequential_bit_for_bit() {
        let site = Site::new(Vec2::ZERO, Vec2::new(22., 14.), 11.85);
        for (seed, recipe) in [
            (613998, Landscape::default()),
            (
                424242,
                crate::environment::Environment::profile("rail")
                    .landscape
                    .clone(),
            ),
            (
                918273,
                crate::environment::Environment::profile("conservatory")
                    .landscape
                    .clone(),
            ),
        ] {
            let vista = generate(seed, site, &recipe).unwrap();
            let got = columns(&vista);
            let want = sequential_columns(&vista);
            assert_eq!(
                bytemuck::cast_slice::<_, u32>(&got),
                bytemuck::cast_slice::<_, u32>(&want),
                "water::columns mismatch for seed {seed}"
            );
        }
    }
}
