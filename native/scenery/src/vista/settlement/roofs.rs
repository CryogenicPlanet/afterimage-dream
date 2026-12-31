//! Roof assemblies share the parcel's eave datum. Each fitting remains an
//! ordinary instance, including during a fold, a district edit or picking.
use super::house::{Kit, cover, guard, sconce};
use super::*;

// Horizontal end cuts keep collision above the eave on steep sites.
fn course(
    out: &mut Vec<Instance>,
    p: Vec3,
    span: Vec2,
    axis: Vec3,
    color: u32,
    seed: f32,
    cover: f32,
) {
    let i = out.len();
    place(
        out,
        Piece::Cornice,
        p,
        vec3(span.x, 1., span.y),
        0.,
        color,
        seed,
    );
    out[i].transform.y_axis = axis.extend(0.);
    out[i].course[0] = cover;
}

pub(super) fn build(
    out: &mut Vec<Instance>,
    eaves: Vec3,
    size: Vec2,
    face: f32,
    floors: u8,
    n: u32,
    [slate, trim, wall]: [u32; 3],
) {
    let r = |i: u32| noise(n.wrapping_add(i));
    let [w, d] = size.to_array();
    let zinc = [0x7f8a93, 0x8b8a8a, 0x76828a][(r(30) * 2.999) as usize];
    let close = vec2(eaves.x, eaves.z).length_squared() < 52. * 52.;
    if close && floors > 1 && r(62) < 0.17 {
        let mut kit = Kit {
            out,
            origin: eaves,
            seed: r(0),
        };
        return garden(&mut kit, r, size, face, [zinc, wall, trim]);
    }
    let attic = r(31) < if floors == 1 { 0.32 } else { 0.77 };
    let rise = if attic { 1.89 + 0.38 * r(32) } else { 0. };
    let pitch = if attic {
        0.52 + 0.58 * r(33)
    } else {
        1.32 + 1.03 * r(33)
    };
    let run = 0.53 + 0.29 * r(34);
    let breadth = if attic { w + 0.24 } else { w + 0.57 };
    let depth = if attic { d + 0.44 - 2. * run } else { d + 0.53 };
    let high = rise + pitch;

    if attic {
        // Both halves lean in to meet the shallow upper hip. A zinc drip
        // edge keeps the original hip footprint and soffit clearance.
        let half = d * 0.5 + 0.17;
        let mut band = |height, size| {
            place(
                out,
                Piece::Cornice,
                eaves + Vec3::Y * height,
                size,
                0.,
                zinc,
                r(0),
            )
        };
        band(0.045, vec3(w + 0.57, 0.09, d + 0.53));
        band(rise, vec3(breadth + 0.055, 0.075, depth + 0.048));
        // Only the two end walls of the attic are exposed.
        place(
            out,
            Piece::Wall {
                columns: 2,
                floors: 1,
            },
            eaves + Vec3::Y * (rise * 0.5),
            vec3(w + 0.205, rise - 0.042, depth - 0.38),
            0.,
            wall,
            r(0),
        );
        let surround = [0xa8917b, 0x78797f, 0x757d7b, 0xb29f8a][(r(39) * 3.999) as usize];
        let count = if r(35) > 0.52 && w > 6.35 { 3 } else { 2 };
        let width = if count == 3 { 1.27 } else { 1.36 };
        let capped = r(36) < 0.62;
        for side in [face, -face] {
            let front = side == face;
            let axis = vec3(0., rise, -side * run);
            let edge = eaves + vec3(0., rise * 0.5, side * (half - run * 0.5));
            // Slightly stagger the ends of the overlapping courses.
            course(
                out,
                edge - Vec3::Z * (side * half * 0.5),
                vec2(w + 0.16 + side * 0.008, half),
                axis,
                slate,
                r(0),
                if r(41) < 0.72 {
                    cover::SLATE
                } else {
                    cover::ZINC
                },
            );
            if !front && r(37) < 0.35 {
                continue;
            }
            let bays = if front { count } else { 2 };
            let step = (w - 0.44) / bays as f32;
            if front && close {
                for i in 0..=bays {
                    let x = (i as f32 - bays as f32 * 0.5) * step;
                    course(
                        out,
                        edge + Vec3::X * x,
                        vec2(0.037, 0.053),
                        axis,
                        zinc,
                        r(0),
                        0.,
                    );
                }
            }
            // Independent room seeds. The window is just the front of
            // the dormer so the zinc cheeks don't sprout side windows.
            for i in 0..bays {
                let x = (i as f32 + 0.5 - bays as f32 * 0.5) * step;
                let seed = r(40 + i + if front { 0 } else { 4 });
                let mut add = |piece, y, inset, size, tint| {
                    let p = eaves + vec3(x, y, side * (half - inset));
                    place(out, piece, p, size, 0., tint, seed);
                };
                let sill = 0.085;
                let head = rise - 0.23;
                let mid = (sill + head) * 0.5;
                let window = Piece::Wall {
                    columns: 1,
                    floors: 1,
                };
                // Seen from the ballroom, faces one centimetre apart land on
                // the same depth and flicker.
                add(
                    Piece::Cornice,
                    mid,
                    run * 0.5 + 0.069,
                    vec3(width + 0.01, head - sill, run + 0.047),
                    zinc,
                );
                add(
                    window,
                    mid,
                    0.016,
                    vec3(width, head - sill, 0.064),
                    surround,
                );
                if front && close {
                    add(
                        Piece::Cornice,
                        sill,
                        0.035,
                        vec3(width + 0.108, 0.097, 0.241),
                        trim,
                    );
                }
                if capped {
                    add(
                        Piece::Roof,
                        head + 0.235,
                        run * 0.5,
                        vec3(width + 0.18, 0.47, run + 0.19),
                        slate,
                    );
                } else {
                    add(
                        Piece::Cornice,
                        head + 0.043,
                        run * 0.5,
                        vec3(width + 0.16, 0.093, run + 0.19),
                        trim,
                    );
                }
            }
        }
    }

    // Match Shape::Roof's 54.4% × 6% ridge. The hip flashing follows
    // each corner line, and the roof lights sit flush in the pitches.
    let center = eaves + Vec3::Y * (rise + pitch * 0.5);
    place(
        out,
        Piece::Roof,
        center,
        vec3(breadth, pitch, depth),
        0.,
        slate,
        r(0),
    );
    // Zinc over a mansard. Rendered houses keep their clay tiles.
    let rendered = matches!((r(0) * 4.999) as u32, 1 | 3 | 4);
    out.last_mut().unwrap().course[0] = if attic && r(42) < 0.85 {
        cover::ZINC_HIP
    } else if rendered && r(42) < 0.6 {
        cover::TILE_HIP
    } else {
        1.
    };
    place(
        out,
        Piece::Cornice,
        eaves + Vec3::Y * (high + 0.024),
        vec3(breadth * 0.55, 0.071, depth * 0.067),
        0.,
        zinc,
        r(0),
    );
    let half_run = depth * 0.47;
    let lit = if r(57) > 0.34 { -face } else { face };
    for side in [-1., 1.] {
        let pivot = center + Vec3::Z * (side * depth * 0.265);
        if close || !attic || r(82) > 0.4 {
            for sign in [-1., 1.] {
                let axis = vec3(-sign * breadth * 0.228, pitch, -side * half_run);
                let p = pivot + Vec3::X * (sign * breadth * 0.386);
                course(out, p, vec2(0.046, 0.071), axis * 0.956, zinc, r(0), 0.);
            }
        }
        if (side == lit && r(56) > 0.14) || r(60) > 0.61 {
            let q = Quat::from_rotation_x(-side * half_run.atan2(pitch));
            let (columns, span, shift) = if r(58) > 0.45 {
                (2, 2.52, 0.95)
            } else {
                (1, 1.29, 2.15)
            };
            let p = pivot + Vec3::X * ((r(59) - 0.5) * shift);
            let size = vec3(span, 1.58, 0.10);
            out.push(Instance {
                piece: Piece::Wall { columns, floors: 1 },
                transform: Mat4::from_scale_rotation_translation(size, q, p),
                color: slate,
                course: [0.; 2],
                seed: r(if side == face { 89 } else { 90 }) * 0.36,
                motion: [0.; 4],
            });
        }
    }

    // Flues climb both party walls in long stacks, one pot to a hearth.
    // Round pots stay in the foreground and distant roofs get square ones.
    let first = if r(13) < 0.5 { -1. } else { 1. };
    let brick = [0x9a6350, 0x8d6250, 0xb4977d][(r(47) * 2.999) as usize];
    let stacks = 1 + (r(48) < 0.58) as u32;
    let pot = if close { Piece::Post } else { Piece::Cornice };
    for row in 0..stacks {
        let x = first * (1. - row as f32 * 2.) * (w * 0.5 - 0.27 - 0.1 * r(74 + row));
        let pots = 2 + (r(51 + row) * r(43 + row) * 6.) as u32;
        let len = 0.31 * pots as f32 + 0.16;
        let z = (r(49 + row) - 0.5) * (d * 0.62 - len).max(0.);
        let top = high + 0.2 + r(53 + row) * 0.85;
        let shaft = top - rise + 0.18;
        let mut add = |piece, y, dz, size, tint, cover| {
            place(out, piece, eaves + vec3(x, y, z + dz), size, 0., tint, r(0));
            out.last_mut().unwrap().course[0] = cover;
        };
        let stack = vec3(0.47, shaft, len);
        add(
            Piece::Cornice,
            top - shaft * 0.5,
            0.,
            stack,
            brick,
            cover::BRICK,
        );
        for (y, over) in [(top - 0.2, 0.06), (top, 0.12)] {
            let cap = vec3(0.47 + over, 0.09, len + over);
            add(Piece::Cornice, y, 0., cap, trim, 0.);
        }
        for j in 0..pots {
            let offset = (j as f32 - (pots - 1) as f32 * 0.5) * 0.31;
            let k = noise(n.wrapping_add(65 + row * 11 + j));
            let h = 0.26 + 0.34 * k * k;
            let size = vec3(0.15 + 0.05 * k, h, 0.15 + 0.05 * k);
            let clay = [0x9c5437, 0xa8674a, 0x7d7266][(k * 2.999) as usize];
            add(pot, top + 0.045 + h * 0.5, offset, size, clay, cover::STONE);
        }
        if close && row == 0 && r(44) < 0.4 {
            // A wireless mast strapped to the stack.
            let mast = 1.5 + 0.9 * r(45);
            let iron = 0x4a4c52;
            let y = top + mast * 0.5 - 0.4;
            add(
                Piece::Iron,
                y,
                len * 0.5,
                vec3(0.026, mast, 0.026),
                iron,
                0.,
            );
            for (k, reach) in [0.86, 0.7, 0.62, 0.54].into_iter().enumerate() {
                let rod = vec3(reach, 0.012, 0.012);
                let y = top + mast - 0.45 - 0.11 * k as f32;
                add(Piece::Iron, y, len * 0.5, rod, iron, 0.);
            }
        }
    }
}

/// A flat roof somebody lives on: a glazed hut, an iron rail, tubs of green
/// and a pergola hung with bulbs.
fn garden(
    kit: &mut Kit,
    r: impl Fn(u32) -> f32,
    size: Vec2,
    face: f32,
    [zinc, wall, trim]: [u32; 3],
) {
    let [w, d] = size.to_array();
    let tile = 0x7a6f64;
    kit.part(
        Piece::Cornice,
        Vec3::Y * 0.07,
        vec3(w + 0.36, 0.14, d + 0.36),
        tile,
    );
    let floor = 0.14;
    guard(
        kit,
        vec3(0., floor, face * (0.1 - d * 0.5)),
        w - 0.1,
        d - 0.2,
        face,
    );
    let hut = vec3(w * 0.52, 2.35, d * 0.34);
    let side = if r(63) < 0.5 { 1. } else { -1. };
    let back = vec3(side * w * 0.2, floor, -face * d * 0.29);
    kit.part(
        Piece::Wall {
            columns: 3,
            floors: 1,
        },
        back + Vec3::Y * (hut.y * 0.5),
        hut,
        wall,
    );
    for (y, over, high, paint) in [(0., 0.44, 0.12, trim), (0.1, 0.3, 0.1, zinc)] {
        kit.part(
            Piece::Cornice,
            back + Vec3::Y * (hut.y + y),
            vec3(hut.x + over, high, hut.z + over),
            paint,
        );
    }
    let door = back + vec3(hut.x / 6., 1.9, face * hut.z * 0.5);
    sconce(kit, door, face, 0xffc98a);
    // The pergola stands towards the street, where its bulbs are seen.
    let wood = 0x5a3f2b;
    let half = vec2(w * 0.24, d * 0.15);
    let yard = vec3(-side * w * 0.2, floor, face * d * 0.24);
    let head = 2.3;
    for x in [-half.x, half.x] {
        for z in [-half.y, half.y] {
            kit.part(
                Piece::Cornice,
                yard + vec3(x, head * 0.5, z),
                vec3(0.09, head, 0.09),
                wood,
            );
        }
        kit.part(
            Piece::Cornice,
            yard + vec3(x, head, 0.),
            vec3(0.08, 0.12, half.y * 2. + 0.5),
            wood,
        );
    }
    for i in 0..5 {
        let z = (i as f32 * 0.5 - 1.) * half.y;
        kit.part(
            Piece::Cornice,
            yard + vec3(0., head + 0.1, z),
            vec3(half.x * 2. + 0.6, 0.09, 0.05),
            wood,
        );
    }
    for z in [-half.y, half.y] {
        let at = kit.origin + yard + Vec3::Y * (head - 0.02);
        let [a, b] = [-half.x, half.x].map(|x| at + vec3(x, 0., z));
        quay::festoon(kit.out, a, b, 0.1);
    }
    for k in 0..3 {
        let long = w * (0.14 + 0.1 * r(64 + k));
        let x = (k as f32 - 1.) * w * 0.31;
        kit.covered(
            cover::LEAVES,
            vec3(x, floor + 0.42, face * (d * 0.5 - 0.34)),
            vec3(long, 0.7 + 0.3 * r(67 + k), 0.4),
            0x35502c,
        );
    }
}
