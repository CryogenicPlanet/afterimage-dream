//! Three curtain-wall silhouettes on the same lobby and parcel footprint:
//! terraced offices, ribbed setbacks and slabs with a projecting lift core.
use super::*;

pub(super) fn tower(
    f: &Field,
    out: &mut Vec<Instance>,
    base: Vec3,
    size: Vec2,
    face: f32,
    key: u32,
    spire: bool,
) {
    let r = |k: u32| noise(key.wrapping_add(k));
    let plot = vec2(base.x, base.z);
    let district = value(plot * 0.027, f.seed ^ 5369);
    let deco = spire || r(56) < 0.30;
    let garden = !deco && r(56) > 0.71;
    // Keep mid-rises along the water, with a second, taller line behind.
    let inland = fade(8., 24., f.bank(plot));
    let width = fade(7., 15., size.x);
    let height = 3.2
        + district * 6.
        + r(52) * 11.
        + inland * 3.5
        + width * 3.
        + if spire {
            4.
        } else if garden {
            -2.6
        } else {
            0.
        };
    let floor_count = (height * f.spec.height).round().clamp(2., 26.) as u8;
    let cladding = f.spec.facade.unwrap_or(
        [0x284257, 0x322f3a, 0x385459, 0x472f33, 0x202a38, 0x283c55][(5.999 * r(54)) as usize],
    );
    let metal = f.spec.roof.unwrap_or(if deco {
        if r(55) > 0.5 { 0xb38b6a } else { 0x998787 }
    } else if r(55) > 0.64 {
        0x716056
    } else {
        0x49505c
    });
    let graphite = 0x242735;
    let lamp = if r(53) > 0.65 {
        0x8cc7ee
    } else {
        f.spec.lights
    };
    let mut part = |kind, p: Vec3, span: Vec3, col| place(out, kind, base + p, span, 0., col, r(0));
    let w = size.x;
    let d = size.y;
    // Ground floor arcade and rain hood.
    let step = 3.15;
    let frontage = d * 0.5 * face;
    part(
        Piece::Stone,
        vec3(0., 0.061, 0.),
        vec3(w + 0.13, 0.121, d + 0.15),
        0x62667c,
    );
    part(
        Piece::Glass {
            columns: (w / 1.48).round().max(4.) as u8,
            floors: 1,
        },
        vec3(0., step * 0.5, 0.),
        vec3(w - 0.27, step, d - 0.38),
        0x394451,
    );
    if base.length() < WALK_LIMIT + 3. {
        // Recess the light into the soffit above a pair of glazed leaves.
        // The steel jambs and handle backs touch the glass at -0.19 m.
        let front = |x, y, offset: f32| vec3(x, y, frontage + offset * face);
        let hood = if r(62) > 0.46 { w - 0.27 } else { w * 0.57 };
        part(
            Piece::Cornice,
            front(0., 2.81, 0.34),
            vec3(hood, 0.16, 1.18),
            metal,
        );
        part(
            Piece::Light,
            front(0., 2.723, 0.61),
            vec3(hood * 0.73, 0.027, 0.058),
            lamp,
        );
        part(
            Piece::Iron,
            front(0., 2.443, -0.124),
            vec3(1.98, 0.106, 0.151),
            metal,
        );
        part(
            Piece::Iron,
            front(0., 0.193, -0.154),
            vec3(1.944, 0.146, 0.087),
            metal,
        );
        part(
            Piece::Iron,
            front(0., 1.272, -0.16),
            vec3(0.036, 2.3, 0.067),
            metal,
        );
        for s in [-1., 1.] {
            for j in [0.25, 0.48] {
                part(
                    Piece::Stone,
                    front(s * j * (w - 0.27), step * 0.5, -0.06),
                    vec3(0.21, step, 0.271),
                    metal,
                );
            }
            part(
                Piece::Iron,
                front(s * 0.946, 1.277, -0.126),
                vec3(0.071, 2.338, 0.133),
                metal,
            );
            part(
                Piece::Iron,
                front(s * 0.129, 1.126, -0.132),
                vec3(0.038, 0.49, 0.126),
                0xb99972,
            );
        }
    }
    // Keep the original return fins or belt at the top of the lobby.
    // A hillside can meet this storey on the uphill side of the lot.
    if r(58) > 0.46 {
        let mullion = 0.5 - 1. / (w / 1.32).round().max(3.);
        for x in [-0.49, -mullion, mullion, 0.49] {
            part(
                Piece::Cornice,
                vec3(x * w, step + 0.55, 0.),
                vec3(0.09, 1.1, d + 0.18),
                metal,
            );
        }
    } else {
        part(
            Piece::Cornice,
            Vec3::Y * step,
            vec3(w + 0.21, 0.136, d + 0.21),
            metal,
        );
    }
    let mut block = |kind, at: Vec2, span: Vec2, [lo, hi]: [f32; 2], tint| {
        // Keep the glass on a setback from repeating the lights directly below.
        let seed = if matches!(kind, Piece::Glass { .. }) && lo > step {
            r(76)
        } else {
            r(0)
        };
        let p = vec3(at.x, (lo + hi) * 0.5, at.y);
        place(
            out,
            kind,
            base + p,
            vec3(span.x, hi - lo, span.y),
            0.,
            tint,
            seed,
        );
    };
    let levels = floor_count - 1;
    let top = step * f32::from(floor_count);
    let upper = if levels >= 6 && (deco || garden) {
        (levels / 4).max(2)
    } else {
        0
    };
    let shoulder = top - step * f32::from(upper);
    let mut span = size;
    let mut axis = Vec2::ZERO;
    // The uphill wall can meet ground up to 2.12 m above the threshold.
    // Keep projecting fins above standing height even there.
    let belt = step + 0.95;
    block(
        Piece::Cornice,
        axis,
        size + 0.23,
        [belt, belt + 0.28],
        graphite,
    );
    for (floors, bottom, end) in [(levels - upper, step, shoulder), (upper, shoulder, top)] {
        if floors == 0 {
            continue;
        }
        let setback = bottom > step;
        if setback {
            if deco {
                span *= 0.69 + 0.09 * r(66);
            } else {
                // Plant the terrace on the street side of the penthouse.
                let recess = (d * 0.35).clamp(1.85, 3.2);
                span -= vec2(0.32, recess);
                axis.y = -face * (recess * 0.5 - 0.09);
            }
        }
        let mean = (span.x * span.y).sqrt();
        let groups = if setback {
            2
        } else {
            (mean / 1.53).round().clamp(3., if deco { 4. } else { 5. }) as u8
        };
        let glass = |length: f32| {
            let columns = if garden {
                (length / 1.08).round().max(2.) as u8
            } else {
                let panes = (length / (0.85 * f32::from(groups))).round().max(1.) as u8;
                groups * panes
            };
            Piece::Glass { columns, floors }
        };
        // The material wraps one column count around all four faces. Cross
        // two slightly recessed slabs for a long plot so each face gets a
        // comparable bay width, with a narrow reveal at the corners.
        let split = span.max_element() > 1.44 * span.min_element();
        let range = [bottom, end];
        if split {
            let front = span - Vec2::X * 0.08;
            let side = span - Vec2::Y * 0.08;
            block(glass(front.x), axis, front, range, cladding);
            block(glass(side.y), axis, side, range, cladding);
        } else {
            block(glass(mean), axis, span, range, cladding);
        }
        block(
            Piece::Cornice,
            axis,
            span + 0.24,
            [end - 0.34, end + 0.37],
            metal,
        );

        if garden {
            // Deep continuous spandrels, paired on the tallest buildings.
            let skip = usize::from(levels.div_ceil(10));
            for j in (1..floors).step_by(skip) {
                let y = bottom + step * f32::from(j);
                block(Piece::Iron, axis, span + 0.33, [y - 0.42, y + 0.31], metal);
            }
            continue;
        }
        let foot = bottom.max(belt + 0.12);
        // Each through-fin terminates on the same glass joint on both
        // elevations. Wide plates take more panes between the fins.
        for i in 1..groups {
            let t = f32::from(i) / f32::from(groups) - 0.5;
            let pier = deco && (i == 1 || i == groups - 1);
            let (kind, rib, reach, tint) = if pier {
                (Piece::Stone, 0.36, 0.46, metal)
            } else {
                (Piece::Iron, 0.134, 0.32, graphite)
            };
            let x = axis + Vec2::X * (t * span.x);
            let z = axis + Vec2::Y * (t * span.y);
            let run = [foot, end + if pier { 0.68 } else { 0. }];
            block(kind, x, vec2(rib, span.y + reach), run, tint);
            block(kind, z, vec2(span.x + reach, rib), run, tint);
        }
        if deco && !setback && !split {
            for s in [-1., 1.] {
                let x = Vec2::X * s * (w * 0.5 - 0.28);
                block(
                    Piece::Stone,
                    x,
                    vec2(0.51, d + 0.21),
                    [foot, end + 0.84],
                    metal,
                );
            }
        } else if !deco {
            // A darker lift core rises past one corner, with a thinner
            // parallel blade and a mechanical storey partway up the slab.
            let hand = if r(64) < 0.5 { -1. } else { 1. };
            let core = vec2(hand * w * 0.386, -face * d * 0.32);
            let plan = size * vec2(0.228, 0.36) + 0.23;
            let rise = 1.55 + 3.1 * r(60);
            let cap = top + rise;
            block(Piece::Cornice, core, plan, [foot, cap], graphite);
            block(
                Piece::Iron,
                core,
                plan + 0.11,
                [cap - 0.27, cap - 0.1],
                metal,
            );
            let x = Vec2::X * hand * (w * 0.5 - 0.34);
            block(
                Piece::Cornice,
                x,
                vec2(0.62, d + 0.29),
                [foot, top + rise * 0.73],
                metal,
            );
            if floors > 9 {
                let y = step * f32::from(1 + floors / 3);
                block(
                    Piece::Cornice,
                    axis,
                    span + 0.17,
                    [y - 0.58, y + 0.63],
                    graphite,
                );
            }
        }
    }
    let stepped = deco && (upper > 0 || spire);
    let height = if stepped {
        1.7 + 1.77 * r(57)
    } else {
        0.83 + 0.91 * r(57)
    };
    let roof = top + 0.28;
    let plant = span * vec2(0.64, 0.62);
    block(Piece::Cornice, axis, plant, [roof, roof + height], graphite);
    if stepped {
        let stone = span * vec2(0.37, 0.69);
        let finial = span * vec2(0.23, 0.43);
        let foot = roof + height * 1.72;
        block(
            Piece::Stone,
            axis,
            stone,
            [roof, roof + height * 1.41],
            metal,
        );
        block(Piece::Iron, axis, finial, [roof, foot], graphite);
        if spire || (floor_count >= 16 && r(59) > 0.69) {
            let tip = foot + 3. + r(60) * 4.2;
            block(Piece::Iron, axis, Vec2::splat(0.118), [foot, tip], metal);
            block(
                Piece::Light,
                axis,
                Vec2::splat(0.1),
                [tip, tip + 0.14],
                0xd84332,
            );
        }
    } else if garden {
        let y = roof + height * 0.81;
        block(Piece::Iron, axis, plant + 0.17, [y, y + 0.13], metal);
        if upper > 0 && r(67) < f.forest(plot) * f.spec.canopy {
            let bed = vec2(0., face * (d * 0.5 - 0.72));
            let curb = [shoulder + 0.32, shoulder + 0.81];
            block(Piece::Stone, bed, vec2(w - 0.53, 0.96), curb, graphite);
            for (i, x) in [(0, -0.285 * w), (1, 0.23 * w)] {
                let tree = Piece::Broadleaf((r(72 + i) * 2.999) as u8);
                let scale = vec3(1.22, 1.9 + 0.94 * r(68 + i), 0.92);
                let root = base + vec3(x, shoulder + 0.77, bed.y);
                place(out, tree, root, scale, 0., f.spec.leaves, r(78 + i));
            }
        }
    }
}
