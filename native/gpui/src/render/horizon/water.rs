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
            let mut count = 0;
            let mut sizes = vec![0; BINS * BINS];
            for part in &vista.instances {
                let m = part.transform;
                let mut p = m.w_axis.truncate();
                if part.piece == Piece::Lantern && count < LAMPS {
                    let i = CELLS + count * 2;
                    head[i] = [p.x, p.y, p.z, part.color as f32];
                    head[i + 1] = part.motion;
                    count += 1;
                    let [cx, cz, spin, _] = part.motion;
                    let pivot = if spin == 0. {
                        p.xz()
                    } else {
                        Vec2::new(cx, cz)
                    };
                    let r = 18. + pivot.distance(p.xz());
                    let [xs, zs] = bounds::<BINS>(pivot, Vec2::splat(r));
                    for z in zs {
                        for x in xs.clone() {
                            let tile = z * BINS + x;
                            let n = sizes[tile];
                            if n < CAP {
                                // Zero ends the list. A cluster contains references,
                                // so an animated lantern need only be stored once.
                                head[FIRST + tile * (CAP / 4) + n / 4][n % 4] = count as f32;
                                sizes[tile] += 1;
                            }
                        }
                    }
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
        let mut count = 0;
        let mut sizes = vec![0; BINS * BINS];
        for part in &vista.instances {
            let m = part.transform;
            let mut p = m.w_axis.truncate();
            if part.piece == Piece::Lantern && count < LAMPS {
                let i = CELLS + count * 2;
                data[i] = [p.x, p.y, p.z, part.color as f32];
                data[i + 1] = part.motion;
                count += 1;
                let [cx, cz, spin, _] = part.motion;
                let pivot = if spin == 0. {
                    p.xz()
                } else {
                    Vec2::new(cx, cz)
                };
                let r = 18. + pivot.distance(p.xz());
                let [xs, zs] = bounds::<BINS>(pivot, Vec2::splat(r));
                for z in zs {
                    for x in xs.clone() {
                        let tile = z * BINS + x;
                        let n = sizes[tile];
                        if n < CAP {
                            data[FIRST + tile * (CAP / 4) + n / 4][n % 4] = count as f32;
                            sizes[tile] += 1;
                        }
                    }
                }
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
