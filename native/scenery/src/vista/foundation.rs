//! The host owns the floor at y=0. A continuous masonry core closes its
//! underside. The facing steps down in complete storeys to the local grade.
use super::*;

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

fn side(f: &Field, g: &mut Grid, out: &mut Vec<Instance>, normal: Vec2, corner: f32) {
    let modern = noise(f.seed ^ 691) < f.spec.modern;
    let storey = if modern { 3.15 } else { 2.84 };
    let depth = normal.abs();
    let along = depth.perp().abs();
    let mid = f.site.center + normal * f.site.half;
    let half = along.dot(f.site.half) - corner + 0.025;
    let bays = (half * 0.5).round().max(1.) as u32;
    let pitch = 2. * half / bays as f32;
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
    for i in 0..bays {
        let pier = mid + along * (i as f32 * pitch - half);
        let p = pier + along * (0.5 * pitch);
        let key = f.seed ^ p.x.to_bits().rotate_left(13) ^ p.y.to_bits();
        let r = noise(key);
        // Use all the triangles touched by the bay. No half-buried windows
        // at a high corner, even after a brush, a flood or a change of seed.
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
                r,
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
        if i % 2 == 1 && ground > f.sea + 0.09 && ground < -3.2 && f.town(pier) > 0.12 {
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

fn facing(f: &Field, g: &mut Grid, out: &mut Vec<Instance>) {
    let s = f.site;
    if f.spec.town == 0. && f.spec.fields.town.is_empty() {
        return;
    }
    // Run the coping and its recessed shadow line continuously round
    // the corners, just below the deck. One quoin serves both faces.
    for (reach, y, color) in [
        (0.145, [-0.174, -0.034], 0xe1bf9c),
        (0.087, [-0.266, -0.162], 0x4e3941),
        (0.123, [-0.313, -0.257], 0xbf8b56),
    ] {
        block(
            out,
            Piece::Cornice,
            s.center,
            (s.half + reach) * 2.,
            y,
            color,
            0.,
        );
    }
    let corner = (s.half.min_element() * 0.62).min(0.41);
    let width = corner + 0.132;
    for x in [-1., 1.] {
        for z in [-1., 1.] {
            let p = s.center + vec2(x, z) * (s.half + 0.132 - width * 0.5);
            let foot = g.span(p, Vec2::splat(width * 0.5)).0 - 0.16;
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
        side(f, g, out, normal, corner);
    }
}

pub(super) fn build(f: &Field, g: &mut Grid, out: &mut Vec<Instance>) {
    let s = f.site;
    let half = s.half - Vec2::splat(0.037);
    let bottom = g.span(s.center, half).0.min(f.sea) - 0.77;
    block(
        out,
        Piece::Stone,
        s.center,
        half * 2.,
        [bottom, -0.052],
        0x645365,
        0.,
    );
    facing(f, g, out);
    let Some([x, w, bed]) = s.corridor else {
        return;
    };
    // One running surface from end to end. The same profile crosses the
    // platform, river and distant cuts without a second set of nearby rails.
    let p = vec2(x, 0.);
    let half = vec2(w - 0.05, 134.);
    let bottom = g.span(p, half).0.min(f.sea) - 0.77;
    block(out, Piece::Stone, p, half * 2., [bottom, bed], 0x645365, 0.);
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
