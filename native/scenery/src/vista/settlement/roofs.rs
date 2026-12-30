//! Roof assemblies share the parcel's eave datum. Each fitting remains an
//! ordinary instance, including during a fold, a district edit or picking.
use super::*;

// Horizontal end cuts keep collision above the eave on steep sites.
fn course(out: &mut Vec<Instance>, p: Vec3, span: Vec2, axis: Vec3, color: u32, seed: f32) {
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
}

pub(super) fn build(
    out: &mut Vec<Instance>,
    eaves: Vec3,
    size: Vec2,
    face: f32,
    floors: u8,
    n: u32,
    [slate, trim]: [u32; 2],
) {
    let r = |i: u32| noise(n.wrapping_add(i));
    let [w, d] = size.to_array();
    let zinc = [0x7d8b97, 0x918687, 0x74818b][(r(30) * 2.999) as usize];
    let close = vec2(eaves.x, eaves.z).length_squared() < 52. * 52.;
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
            slate,
            r(38),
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
                add(
                    Piece::Cornice,
                    mid,
                    run * 0.5 + 0.019,
                    vec3(width + 0.01, head - sill, run + 0.047),
                    zinc,
                );
                add(
                    window,
                    mid,
                    -0.009,
                    vec3(width, head - sill, 0.014),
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
                course(out, p, vec2(0.046, 0.071), axis * 0.956, zinc, r(0));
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
            let size = vec3(span, 1.58, 0.036);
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

    // Shared flues sit near party walls. Keep round chimney pots in the
    // foreground and use the cheaper square section on distant rooftops.
    let side = if r(13) < 0.5 { -1. } else { 1. };
    let brick = [0xa96651, 0x976551, 0xc1987d][(r(47) * 2.999) as usize];
    let stacks = if r(48) < 0.27 { 2 } else { 1 };
    let pot = if close { Piece::Post } else { Piece::Cornice };
    for row in 0..stacks {
        let x = side * (1. - row as f32 * 2.) * (w * 0.5 - 0.32 - 0.49 * r(74 + row));
        let z = (r(49 + row) - 0.5) * d * 0.36;
        let pots = if r(51 + row) > 0.52 { 3 } else { 2 };
        let len = 0.288 * pots as f32 + 0.12;
        let top = high + 0.14 + r(53 + row) * 0.49;
        let shaft = top - rise + 0.18;
        let mut add = |piece, y, dz, size, tint| {
            place(out, piece, eaves + vec3(x, y, z + dz), size, 0., tint, r(0))
        };
        add(
            Piece::Stone,
            top - shaft * 0.5,
            0.,
            vec3(0.47, shaft, len),
            brick,
        );
        add(Piece::Cornice, top, 0., vec3(0.574, 0.125, len + 0.1), trim);
        for j in 0..pots {
            let offset = (j as f32 - (pots - 1) as f32 * 0.5) * 0.288;
            let h = 0.32 + 0.21 * r(65 + row * 3 + j);
            add(
                pot,
                top + 0.051 + h * 0.5,
                offset,
                vec3(0.184, h, 0.184),
                0x9c5437,
            );
        }
    }
}
