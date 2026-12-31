//! The host owns the floor at y=0. A continuous masonry core closes its
//! underside, behind either inhabited floors or a recessed stone arcade.
mod arcade;
use super::*;

const STOREY: f32 = 2.84;

fn block(
    out: &mut Vec<Instance>,
    kind: Piece,
    p: Vec2,
    size: Vec2,
    y: [f32; 2],
    color: u32,
    seed: f32,
) {
    place(
        out,
        kind,
        vec3(p.x, (y[0] + y[1]) * 0.5, p.y),
        vec3(size.x, y[1] - y[0], size.y),
        0.,
        color,
        seed,
    );
}

fn side(f: &Field, g: &mut Grid, out: &mut Vec<Instance>, normal: Vec2, corner: f32, inset: f32) {
    let modern = noise(f.seed ^ 691) < f.spec.modern;
    let storey = if modern { 3.15 } else { STOREY };
    let depth = normal.abs();
    let along = depth.perp().abs();
    let mid = f.site.center + normal * f.site.half;
    let half = along.dot(f.site.half) - corner + 0.025;
    let spacing = if inset > arcade::SKIN && f.town(mid) < arcade::URBAN {
        (3.5 + 0.28 * f.site.drop).min(7.6) + noise(f.seed ^ 1845) * 0.48
    } else {
        4.
    };
    // A town brush can leave a rural bay on an otherwise urban side.
    let limit = if inset > arcade::SKIN {
        16.
    } else {
        f32::INFINITY
    };
    let bays = (2. * half / spacing).round().clamp(1., limit) as u32;
    let pitch = 2. * half / bays as f32;
    for i in 0..bays {
        let pier = mid + along * (i as f32 * pitch - half);
        let p = pier + along * (0.5 * pitch);
        let key = f.seed ^ p.x.to_bits().rotate_left(13) ^ p.y.to_bits();
        let r = noise(key);
        if inset > arcade::SKIN {
            if f.town(p) < arcade::URBAN {
                arcade::bay(
                    f,
                    g,
                    out,
                    arcade::Bay {
                        normal,
                        p,
                        pitch,
                        inset,
                        key,
                        index: i,
                    },
                );
                continue;
            }
            // A painted street can meet the open arcade halfway along a side.
            block(
                out,
                Piece::Stone,
                p - normal * (0.5 * inset + 0.05),
                along * pitch + depth * (inset + 0.03),
                [
                    g.span(p, along * (pitch * 0.5) + depth * inset).0 - 0.2,
                    -0.22,
                ],
                0x8c7c73,
                r,
            );
        }
        // Every exposed strip bites 9 cm into the footprint, through the
        // recessed core. The outermost lip stays within the 15 cm setback.
        let mut strip = |kind, p, width, y, reach: f32, color, seed| {
            block(
                out,
                kind,
                p + normal * ((reach - 0.09) * 0.5),
                along * width + depth * (reach + 0.09),
                y,
                color,
                seed,
            );
        };
        // Use the highest touched triangle to keep all sills clear.
        let high = g.span(p, along * (pitch * 0.5) + depth * 0.14).1.max(f.sea);
        let floors = ((-0.78 - high) / storey).floor().clamp(0., 18.) as u8;
        if floors > 0 && pitch > 1.42 && f.town(p) > 0.08 {
            let (kind, tint) = if modern {
                let columns = ((pitch - 0.18) / 1.37).round().max(2.) as u8;
                (Piece::Glass { columns, floors }, 0x4a687a)
            } else {
                let columns = ((pitch - 0.18) / 1.78).round().max(1.) as u8;
                (Piece::Wall { columns, floors }, 0xb38779)
            };
            let sill = |n: u8| -0.29 - n as f32 * storey;
            strip(
                kind,
                p,
                pitch - 0.18,
                [sill(floors), sill(0)],
                0.032,
                f.spec.facade.unwrap_or(tint),
                // One building: every bay keeps to the first manner of facade().
                0.19 * r,
            );
            for n in 1..=floors {
                let y = sill(n);
                strip(
                    Piece::Cornice,
                    p,
                    pitch - 0.08,
                    [y - 0.08, y + 0.062],
                    0.077,
                    0xd6b795,
                    r,
                );
            }
        }
        if i == 0 {
            continue;
        }
        let foot = g.span(pier, Vec2::splat(0.18)).0 - 0.16;
        strip(Piece::Stone, pier, 0.33, [foot, -0.246], 0.102, 0xa58579, r);
        strip(
            Piece::Cornice,
            pier,
            0.48,
            [-0.51, -0.26],
            0.137,
            0xe3bf92,
            r,
        );
        // Light the approach from actual sconces on the outer piers.
        let ground = g.sample(pier + normal * 0.12);
        if i % 2 == 1
            && ground > f.sea + 0.09
            && ground < -3.2
            && f.town(pier) > 0.12
            && ground + 1.85 > g.span(pier, Vec2::splat(0.15)).1
        {
            let y = ground + 2.23;
            strip(
                Piece::Iron,
                pier,
                0.24,
                [y - 0.37, y + 0.37],
                0.125,
                0x4b3535,
                r,
            );
            strip(
                Piece::Lantern,
                pier,
                0.15,
                [y - 0.25, y + 0.25],
                0.147,
                f.spec.lights,
                r,
            );
            g.light(pier + normal * 0.28, 3.72, 1.22);
        }
    }
}

fn facing(f: &Field, g: &mut Grid, out: &mut Vec<Instance>, inset: f32) {
    let s = f.site;
    if inset == arcade::SKIN && f.spec.town == 0. && f.spec.fields.town.is_empty() {
        return;
    }
    // Run the coping and its recessed shadow line continuously round
    // the corners, just below the deck. One quoin serves both faces.
    for (reach, y, color) in [
        (0.145, [-0.174, -0.034], 0xe1bf9c),
        (0.087, [-0.266, -0.162], 0x4e3941),
        (0.123, [-0.313, -0.257], 0xbf8b56),
    ] {
        if inset == arcade::SKIN {
            block(
                out,
                Piece::Cornice,
                s.center,
                (s.half + reach) * 2.,
                y,
                color,
                0.,
            );
            continue;
        }
        // The recessed wall already closes the underside. A narrow rim
        // avoids tessellating three hidden, deck-sized slabs in a fold.
        let inner = s.half - 0.22;
        let outer = s.half + reach;
        let width = 0.22 + reach;
        for side in [-1., 1.] {
            let mid = (outer + inner) * (0.5 * side);
            block(
                out,
                Piece::Cornice,
                s.center + Vec2::X * mid.x,
                vec2(width, 2. * outer.y),
                y,
                color,
                0.,
            );
            block(
                out,
                Piece::Cornice,
                s.center + Vec2::Y * mid.y,
                vec2(2. * inner.x, width),
                y,
                color,
                0.,
            );
        }
    }
    let corner = (s.half.min_element() * 0.62).min(0.41).max(inset + 0.08);
    let lip = if inset > arcade::SKIN { 0.031 } else { 0.132 };
    let width = corner + lip;
    for x in [-1., 1.] {
        for z in [-1., 1.] {
            let p = s.center + vec2(x, z) * (s.half + lip - width * 0.5);
            let (lo, hi) = g.span(
                p,
                Vec2::splat(width * 0.5 + if inset > arcade::SKIN { 0.12 } else { 0. }),
            );
            let foot = lo - 0.16;
            if inset > arcade::SKIN && hi.max(f.sea) < -1.1 {
                let q = p + vec2(x, z) * 0.039;
                let a = Vec2::splat(width + 0.13);
                block(out, Piece::Stone, q, a, [-0.88, -0.306], 0xe2c69b, 0.);
                block(
                    out,
                    Piece::Cornice,
                    q,
                    a + 0.01,
                    [-0.94, -0.84],
                    0x876b55,
                    0.,
                );
                if hi.max(f.sea) < -2.6 {
                    let y = g.sample(p) + 1.07;
                    block(out, Piece::Stone, q, a, [foot, y], 0x9f8871, 0.);
                    block(
                        out,
                        Piece::Cornice,
                        q,
                        a + 0.02,
                        [y - 0.05, y + 0.16],
                        0xd7b78d,
                        0.,
                    );
                }
            }
            block(
                out,
                Piece::Stone,
                p,
                Vec2::splat(width),
                [foot, -0.246],
                0xb9977f,
                0.,
            );
        }
    }
    for normal in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
        side(f, g, out, normal, corner, inset);
    }
}

pub(super) fn build(f: &Field, g: &mut Grid, out: &mut Vec<Instance>) {
    let s = f.site;
    let inset = arcade::inset(f);
    let half = s.half - Vec2::splat(inset);
    let bottom = g.span(s.center, half).0.min(f.sea) - 0.77;
    block(
        out,
        Piece::Stone,
        s.center,
        half * 2.,
        [bottom, -0.052],
        if inset > arcade::SKIN {
            0x73747b
        } else if f.spec.town == 0. {
            f.spec.facade.unwrap_or(0xb6a28d)
        } else {
            0x645365
        },
        0.,
    );
    // A platform can overlap the track reservation. Keep all new trim
    // (including the 145mm coping) tucked behind the old slab edge there.
    let mut seat = s;
    if inset > arcade::SKIN
        && let Some([x, w, _]) = s.corridor
    {
        let dx = x - s.center.x;
        if (s.half.x..s.half.x + w + 0.15).contains(&dx.abs()) {
            seat.center.x -= dx.signum() * 0.1;
            seat.half.x -= 0.1;
        }
    }
    facing(&Field { site: seat, ..*f }, g, out, inset);
    let Some([x, w, bed]) = s.corridor else {
        return;
    };
    // One running surface from end to end. The same profile crosses the
    // platform, river and distant cuts without a second set of nearby rails.
    let p = vec2(x, 0.);
    let detailed = w >= 1.46 && inset > arcade::SKIN;
    let half = vec2(w - 0.05, 134.);
    let bottom = g.span(p, half).0.min(f.sea) - 0.77;
    let (size, color) = if detailed {
        (vec2(2. * w - 0.36, 268.), 0x928275)
    } else {
        (half * 2., 0x645365)
    };
    block(out, Piece::Stone, p, size, [bottom, bed], color, 0.);
    if detailed {
        // An impost every eight ties, below the existing running surface
        // and entirely inside the reserved strip.
        for side in [-1., 1.] {
            block(
                out,
                Piece::Stone,
                p + Vec2::X * (side * (w - 0.16)),
                vec2(0.25, 268.),
                [bed - 0.36, bed - 0.16],
                0xc7aa87,
                0.,
            );
        }
        for i in -24i32..=24 {
            let at = vec2(x, i as f32 * 8. * 0.69);
            let size = vec2(2. * w - 0.04, 0.48);
            let low = g.span(at, size * 0.5).0;
            if low.max(f.sea) < bed - 0.39 {
                block(
                    out,
                    Piece::Stone,
                    at,
                    size,
                    [low - 0.16, bed - 0.21],
                    0xb69c85,
                    0.,
                );
                block(
                    out,
                    Piece::Cornice,
                    at,
                    size + vec2(0.02, 0.20),
                    [bed - 0.55, bed - 0.31],
                    0xd8b98f,
                    0.,
                );
            }
        }
    }
    block(
        out,
        Piece::Cornice,
        p,
        vec2(2. * w, 268.02),
        [bed - 0.185, bed + 0.021],
        0x433942,
        0.,
    );
    // A narrow reserved strip can take a retaining wall but no full gauge line.
    if w < TRACK_HALF {
        return;
    }
    let sleeper = (2. * half.x).min(2.56);
    for i in -192..=192 {
        block(
            out,
            Piece::Cornice,
            vec2(x, i as f32 * 0.69),
            vec2(sleeper, 0.245),
            [bed + 0.01, bed + 0.12],
            0x71473b,
            0.,
        );
    }
    for s in [-1., 1.] {
        let rail = p + Vec2::X * (s * crate::line::HALF_GAUGE);
        block(
            out,
            Piece::Iron,
            rail,
            vec2(0.112, 265.4),
            [bed + 0.116, bed + RAIL_HEAD],
            0x87736c,
            0.35,
        );
    }
}

#[cfg(test)]
mod tests;
