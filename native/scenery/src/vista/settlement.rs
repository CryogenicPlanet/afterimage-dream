use super::*;

mod crossing;
mod roofs;

pub(super) struct Lot {
    pub center: Vec2,
    pub half: Vec2,
}
impl Lot {
    pub fn contains(&self, p: Vec2, radius: f32) -> bool {
        ((p - self.center).abs() - self.half).max_element() < radius
    }
}

fn lamp(out: &mut Vec<Instance>, p: Vec3, lights: u32, r: f32) {
    let iron = 0x382f38;
    let gold = 0xab7446;
    let mut add =
        |piece, y, w, h, color| place(out, piece, p + Vec3::Y * y, vec3(w, h, w), 0., color, r);
    // Fluted pedestal and cast socket. The lit glass is enclosed in a
    // narrow cage so that the bulbs also read at eye level.
    for (y, w, h, color) in [
        (0.045, 0.31, 0.17, iron),
        (0.29, 0.212, 0.34, iron),
        (0.47, 0.228, 0.065, gold),
        (0.55, 0.146, 0.12, iron),
        (1.38, 0.083, 1.6, iron),
        (2.065, 0.14, 0.068, gold),
        (2.147, 0.205, 0.11, iron),
        (2.21, 0.351, 0.074, iron),
        (2.258, 0.324, 0.030, gold),
        (2.768, 0.409, 0.049, gold),
        (2.941, 0.085, 0.167, gold),
    ] {
        add(Piece::Post, y, w, h, color);
    }
    add(Piece::Lantern, 2.502, 0.229, 0.462, lights);
    add(Piece::Iron, 2.324, 0.279, 0.022, iron);
    add(Piece::Iron, 2.663, 0.301, 0.021, iron);
    add(Piece::Iron, 2.743, 0.358, 0.055, iron);
    add(Piece::Spire, 2.847, 0.258, 0.174, iron);
    for dx in [-0.124, 0.124] {
        for dz in [-0.124, 0.124] {
            place(
                out,
                Piece::Iron,
                p + vec3(dx, 2.489, dz),
                vec3(0.024, 0.473, 0.024),
                0.,
                iron,
                r,
            );
        }
    }
}

pub(super) mod primrose;
mod quay;

// Z is the direction of the span. Shear both end faces to meet the next
// course exactly, including the deck surface used for walking.
fn course(
    out: &mut Vec<Instance>,
    piece: Piece,
    p: Vec3,
    size: Vec3,
    rise: f32,
    color: u32,
    [a, b, station]: [f32; 3],
) {
    let mut transform = Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, p);
    transform.z_axis.y = rise;
    out.push(Instance {
        piece,
        transform,
        color,
        course: [a, b],
        seed: station,
        motion: [0.; 4],
    });
}

fn bridge(f: &Field, g: &mut Grid, out: &mut Vec<Instance>, site: Crossing, lots: &mut Vec<Lot>) {
    let Crossing { x, style } = site;
    if style == Bridges::None || f.spec.river <= if style == Bridges::Garden { 1.45 } else { 2.7 } {
        return;
    }
    // Narrow arch segments share the deck curve. Both abutments start
    // below the bank, even when the river turns.
    let (z, r) = f.river(x);
    let length = r + 2.85;
    let half = vec2(
        match style {
            Bridges::Garden => 1.21,
            _ => 1.87,
        },
        length,
    );
    let c = vec2(x, z);
    if (style == Bridges::Auto && f.town(c) < 0.15)
        || f.site.distance(c + Vec2::Y * (length + 1.)) < 1.
        || f.site
            .corridor
            .is_some_and(|[u, w, _]| (x - u).abs() < w + 2.8)
    {
        return;
    }
    if lots
        .iter()
        .any(|l| ((c - l.center).abs() - l.half - half).max_element() < 0.2)
    {
        return;
    }
    let y0 = g.sample(vec2(x, z - length));
    let y1 = g.sample(vec2(x, z + length));
    let water = f.sea;
    if (y0 - y1).abs() > 2.5 || y0.min(y1) < water || y0.max(y1) > water + 5. {
        return;
    }
    let (min, high) = g.span(c, half);
    if high > y0.max(y1) + 0.86 || min >= water {
        return;
    }
    lots.push(Lot {
        center: c,
        half: half + Vec2::splat(0.35),
    });
    if style == Bridges::Garden {
        let bridge = crossing::Span::new(f, c, [y0, y1], r, min);
        bridge.build(f, g, out);
        primrose::plant(f, g, out, x, lots);
        return;
    }
    let deck = |t: f32| blend(y0, y1, 0.5 + 0.5 * t) + 0.048 + (1. - t * t) * r.min(9.) * 0.201;
    let count = (length * 3.7).ceil() as usize;
    let step = 2. * length / count as f32;
    let interval = 0.46;
    let spacing = interval * length;
    // Retain the ellipse through the centres of the original arch blocks.
    // The visible vault joins their outer ends, so the opening gains a
    // continuous underside without lowering a full-width stone into it.
    let soffit = |distance: f32| {
        let phase = (distance / r).clamp(0., 1.);
        water - 0.24 + (deck(0.) - water - 0.42) * (1. - phase * phase).sqrt()
    };
    // Keep the piers behind the first course with full headroom, even
    // over a narrow cut with its water level lowered.
    let clearance = water + 1.78;
    let mut toe = ((length - r + 0.59) / step).round() as usize;
    while toe > 0 && soffit(length - (toe as f32 - 0.5) * step) >= clearance {
        toe -= 1;
    }
    let opening = length - toe as f32 * step;
    let intrados = |t: f32| (soffit((length * t).abs() - step * 0.5) + 0.065).min(deck(t) - 0.51);
    let iron = 0x373540;
    let brass = 0xc99250;
    for i in 0..count {
        let t0 = 2. * i as f32 / count as f32 - 1.;
        let t1 = 2. * (i + 1) as f32 / count as f32 - 1.;
        let t = 0.5 * (t0 + t1);
        let y = 0.5 * (deck(t0) + deck(t1));
        let rise = deck(t1) - deck(t0);
        let d = z + length * t;
        // Slabs and rails keep one material coordinate along the span.
        // Apply the lamp falloff per fragment, even across section joins.
        let station = length * t;
        let strip = [step, spacing, station];
        course(
            out,
            Piece::Deck,
            vec3(x, y - 0.13, d),
            vec3(3.32, 0.26, step),
            rise,
            0x9d8990,
            strip,
        );
        // Shear the vault as well as the deck. The dark inner lining
        // closes every mortar joint between the projecting voussoirs.
        let mut bottom = min - 0.24;
        if (toe..count - toe).contains(&i) {
            let [a, b] = [t0, t1].map(intrados);
            let slope = b - a;
            let base = (a + b) * 0.5;
            let height = (slope.abs() + 0.027).clamp(0.13, 0.39);
            bottom = (a.max(b) + 0.009).min(a.min(b) + height - 0.01);
            course(
                out,
                Piece::Stone,
                vec3(x, base + height * 0.5, d),
                vec3(3.159, height, step),
                slope,
                0x50474b,
                [base + height * 0.5 - (min - 0.24), -height, station],
            );
            // A bronze beam with two lights marks each limit of the
            // navigable channel at its original standing clearance.
            let sill = soffit(station.abs());
            if sill < clearance && soffit(station.abs() - step) >= clearance {
                let height = (a.max(b) - sill + 0.03).max(0.132);
                place(
                    out,
                    Piece::Iron,
                    vec3(x, sill + height * 0.5, d),
                    vec3(3.176, height, step + 0.005),
                    0.,
                    0x684530,
                    0.29,
                );
                for side in [-1., 1.] {
                    place(
                        out,
                        Piece::Light,
                        vec3(x + side * 1.587, sill + 0.06, d),
                        vec3(0.006, 0.069, 0.14),
                        0.,
                        f.spec.lights,
                        0.42,
                    );
                }
            }
            let keystone = station.abs() < step * 0.75;
            let tint = [0xbfa485, 0xad9281, 0xc5a98e, 0xcab499]
                [(noise(f.seed ^ i as u32) * 3.999) as usize];
            let (width, h, color) = if keystone {
                (3.175, 0.37, 0xe0b481)
            } else {
                (3.174, 0.267 + slope.abs() * 0.19, tint)
            };
            course(
                out,
                Piece::Cornice,
                vec3(x, base + h * 0.5 - 0.044, d),
                vec3(width, h, step - 0.014),
                slope,
                color,
                [0., 0., 0.],
            );
        }
        let shoulder = y - 0.111 - rise.abs() * 0.5;
        let middle = (shoulder + bottom) * 0.5;
        let height = (shoulder - bottom).max(0.14);
        course(
            out,
            Piece::Stone,
            vec3(x, middle, d),
            vec3(
                if station.abs() > opening { 3.171 } else { 3.15 },
                height,
                step + 0.005,
            ),
            0.,
            0xa2836e,
            [middle - (min - 0.24), -height, station],
        );
        for side in [-1., 1.] {
            let p = vec3(x + side * 1.56, y, d);
            for (offset, w, h, c) in [
                (-0.174, 0.39, 0.139, brass),
                (-0.033, 0.317, 0.156, iron),
                (0.107, 0.129, 0.076, brass),
                (0.862, 0.096, 0.047, iron),
                (0.952, 0.146, 0.069, brass),
            ] {
                course(
                    out,
                    Piece::Iron,
                    p + Vec3::Y * offset,
                    vec3(w, h, step),
                    rise,
                    c,
                    strip,
                );
            }
            for dz in [-0.25, 0.25] {
                let along = station + step * dz;
                let gap = along - (along / spacing).round() * spacing;
                let light = 1. / (1. + 0.44 * gap * gap);
                let q = p + vec3(0., 0.466 + rise * dz, step * dz);
                place(
                    out,
                    Piece::Iron,
                    q,
                    vec3(0.045, 0.95, 0.045),
                    0.42,
                    iron,
                    light,
                );
                place(
                    out,
                    Piece::Iron,
                    q + Vec3::Y * 0.08,
                    vec3(0.083, 0.089, 0.083),
                    0.62,
                    brass,
                    light,
                );
            }
            for sign in [-1., 1.] {
                course(
                    out,
                    Piece::Iron,
                    p + Vec3::Y * 0.487,
                    vec3(0.032, 0.038, step),
                    rise + sign * 0.741,
                    iron,
                    strip,
                );
            }
        }
    }
    // Cast civic seal sunk into both faces of the keystone.
    for side in [-1., 1.] {
        for (offset, w, c) in [
            (1.585, 0.301, 0xce9452),
            (1.586, 0.246, 0x353938),
            (1.587, 0.132, 0xce9143),
        ] {
            let pos = vec3(x + side * offset, intrados(0.) + 0.145, z);
            let transform = Mat4::from_scale_rotation_translation(
                vec3(w, 0.0058, w),
                Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                pos,
            );
            out.push(Instance {
                piece: Piece::Post,
                transform,
                color: c,
                course: [0.; 2],
                seed: 0.92,
                motion: [0.; 4],
            });
        }
    }
    // Stone piers carry the cap and the caged low-water markers.
    for end in [-1., 1.] {
        let d = z + end * (opening + 0.65);
        let top = deck(end * (opening + 1.31) / length) - 0.186;
        let mut block = |width, depth, lo, hi, c| {
            if hi > lo {
                place(
                    out,
                    Piece::Stone,
                    vec3(x, (lo + hi) * 0.5, d),
                    vec3(width, hi - lo, depth),
                    0.,
                    c,
                    0.,
                );
            }
        };
        block(3.18, 1.29, min - 0.24, (water + 0.19).min(top), 0x514f51);
        block(3.175, 1.09, water - 0.02, top, 0xbb957a);
        block(
            3.18,
            1.22,
            water + 0.23,
            (water + 0.34).min(top - 0.165),
            0xe2bc8b,
        );
        block(3.18, 1.22, top - 0.16, top, 0xe9cea6);
        if top > water + 0.99 {
            for side in [-1., 1.] {
                let p = vec3(x + side * 1.555, water + 0.62, d);
                place(out, Piece::Iron, p, vec3(0.067, 0.44, 0.62), 0., iron, 0.54);
                place(
                    out,
                    Piece::Light,
                    p + vec3(side * 0.032, 0.062, 0.),
                    vec3(0.005, 0.112, 0.461),
                    0.,
                    f.spec.lights,
                    0.27,
                );
                for dz in [-0.21, 0., 0.21] {
                    place(
                        out,
                        Piece::Iron,
                        p + vec3(side * 0.033, 0., dz),
                        vec3(0.004, 0.32, 0.045),
                        0.,
                        brass,
                        0.95,
                    );
                }
            }
        }
    }
    for i in -2..=2 {
        let t = i as f32 * interval;
        let d = z + length * t;
        for side in [-1., 1.] {
            let p = vec3(x + side * 1.56, deck(t), d);
            // Stepped stone newels carry the lanterns, with the inner
            // face kept behind the existing cast-iron foot.
            let base = p + Vec3::X * (0.012 * side);
            for (offset, w, h, c) in [
                (0.039, 0.232, 0.30, 0x937563),
                (0.517, 0.225, 0.79, 0xc6a581),
                (0.897, 0.234, 0.072, 0x7d5841),
                (0.979, 0.232, 0.102, 0xe8c493),
            ] {
                place(
                    out,
                    Piece::Cornice,
                    base + Vec3::Y * offset,
                    vec3(w, h, 0.218),
                    0.,
                    c,
                    0.,
                );
            }
            // Brass socket at the shoulder of the post.
            place(
                out,
                Piece::Post,
                p + Vec3::Y * 1.047,
                vec3(0.158, 0.072, 0.158),
                0.,
                brass,
                1.,
            );
            lamp(out, p, f.spec.lights, t);
            g.light(vec2(p.x, d), 4.2, 0.89);
        }
    }
}
fn walk(f: &Field, g: &mut Grid, out: &mut Vec<Instance>, lots: &[Lot]) {
    // Quay furniture follows both banks. Reject flooded or raised patches
    // from subsequent terrain edits. Keep landings by the bridge clear.
    if f.spec.river < 2. {
        return;
    }
    for side in [-1., 1.] {
        for i in -11i32..=11 {
            let key =
                f.seed.wrapping_add(((i + 16) * 33) as u32) ^ if side > 0. { 72183 } else { 0 };
            let x = (i as f32 + 0.5) * 6.8 + side * 1.88;
            let (z, w) = f.river(x);
            let p = vec2(x, z + side * (w + 1.93));
            let y = g.sample(p);
            if f.town(p) < 0.12
                || f.site.distance(p) < 1.6
                || lots.iter().any(|l| l.contains(p, 1.3))
                || y < f.sea + 0.16
                || (y + f.site.drop - 1.18).abs() > 0.25
            {
                continue;
            }
            let r = noise(key);
            let mark = g.mark(out);
            let number = (i + 12) as u32 + if side > 0. { 11000 } else { 10000 };
            if r < 0.49 * f.forest(p) / 0.64 {
                let h = 2.66 + noise(key ^ 27) * 3.85;
                let rad = 0.59 + 0.53 * noise(key ^ 48);
                let base = vec3(x, y, p.y);
                place(
                    out,
                    Piece::Stone,
                    base,
                    vec3(1.37, 0.841, 1.37),
                    0.,
                    0x856868,
                    r,
                );
                place(
                    out,
                    Piece::Cornice,
                    base + Vec3::Y * 0.404,
                    vec3(1.48, 0.129, 1.48),
                    0.,
                    0xdfae77,
                    r,
                );
                let variant = (i.unsigned_abs() % 3) as u8;
                let broad = noise(key ^ 3255) < f.spec.canopy;
                let species = if broad {
                    Piece::Broadleaf(variant)
                } else {
                    Piece::Pine(variant)
                };
                let radius = rad * if broad { 1.45 } else { 1. };
                place(
                    out,
                    species,
                    base + Vec3::Y * 0.41,
                    vec3(radius, h, radius),
                    5.8 * r,
                    f.spec.leaves,
                    r,
                );
                understory::planter(out, base, key, f.spec.leaves);
                // A little light under the planter lip catches the flower bed.
                for dx in [-0.48, 0.48] {
                    place(
                        out,
                        Piece::Light,
                        base + vec3(dx, 0.319, -side * 0.689),
                        vec3(0.124, 0.045, 0.022),
                        0.,
                        f.spec.lights,
                        r,
                    );
                }
                g.light(p, 2.4, -0.57);
                g.group(mark, f, out, "tree", number, p);
            } else if r < 0.76 {
                quay::bench(g, out, p, side, r);
                g.light(p, 1.18, -0.42);
                g.group(mark, f, out, "bench", number, p);
            }
        }
    }
}
fn banks(f: &Field, g: &mut Grid, out: &mut Vec<Instance>, lots: &mut Vec<Lot>) {
    if f.spec.river < 1.0 {
        return;
    }
    let reserved = lots.len();
    let seeded = [-56., -5.4, 46.].map(|at| Crossing {
        x: at + 2.8 * f.phase.sin(),
        style: f.spec.bridges,
    });
    let sites = if f.spec.crossings.is_empty() {
        seeded.as_slice()
    } else {
        &f.spec.crossings
    };
    for (idx, &site) in sites.iter().enumerate() {
        let x = site.x;
        let mark = g.mark(out);
        bridge(f, g, out, site, lots);
        g.group(
            mark,
            f,
            out,
            "bridge",
            idx as u32 + 1,
            vec2(x, f.river(x).0),
        );
    }
    if f.spec.town == 0. && f.spec.fields.town.is_empty() {
        return;
    }
    quay::facing(f, g, out, &lots[..reserved], &lots[reserved..]);
    for side in [-1., 1.] {
        for i in -15..=15 {
            let x = i as f32 * 6.8 + side * 1.88;
            let (z, w) = f.river(x);
            let p = vec2(x, z + side * (w + 1.24));
            if f.site.distance(p) < 1. || lots.iter().any(|l| l.contains(p, 0.82)) {
                continue;
            }
            let y = g.sample(p);
            if y < f.sea + 0.08 || (y + f.site.drop - 1.18).abs() > 0.71 {
                continue;
            }
            let k = noise(f.seed.wrapping_add((i + 20) as u32));
            if k >= f.town(p) * 2. {
                continue;
            }
            let mark = g.mark(out);
            g.light(p, 4.7, 1.64);
            // A shoe set below grade seats the iron on the sloping walk.
            let base = vec3(p.x, y, p.y);
            place(
                out,
                Piece::Stone,
                base - Vec3::Y * 0.092,
                vec3(0.212, 0.356, 0.212),
                0.,
                0x91755e,
                k,
            );
            place(
                out,
                Piece::Post,
                base + Vec3::Y * 0.098,
                vec3(0.211, 0.05, 0.211),
                0.,
                0xaa7845,
                k,
            );
            lamp(out, base - Vec3::Y * 0.09, f.spec.lights, k);
            g.group(
                mark,
                f,
                out,
                "lamp",
                (i + 16) as u32 + if side > 0. { 100 } else { 0 },
                p,
            );
            lots.push(Lot {
                center: p,
                half: Vec2::splat(0.33),
            });
        }
    }
}

fn house(
    f: &Field,
    g: &mut Grid,
    out: &mut Vec<Instance>,
    lot: &Lot,
    n: u32,
    face: f32,
    landmark: bool,
) -> bool {
    let r = |i: u32| noise(n.wrapping_add(i));
    let (lo, hi) = g.span(lot.center, lot.half);
    if lo < f.sea - 0.01 || hi - lo > 5.4 || hi > 19. {
        return false;
    }
    let width = lot.half.x * 2. - 0.56;
    let depth = lot.half.y * 2. - 0.56;
    // Set the sill from the landing, not the high corner of a
    // hillside lot. The back can be cut into the bank by up to a storey.
    let threshold = g.sample(lot.center + Vec2::Y * (lot.half.y + 0.16) * face);
    let base = (threshold + 0.24).min(hi + 0.21);
    if hi - base > 2.12 || base - lo > 3.15 {
        return false;
    }
    let floors = (((if landmark { 5. } else { 1.8 + 2.91 * r(1) }) * f.spec.height).round() as u8)
        .clamp(1, 18);
    let h = floors as f32 * 2.84;
    let color = f.spec.facade.unwrap_or(
        [
            0xd6b28e, 0xb8b1a4, 0xad7865, 0xa8a3a1, 0xdcc4a4, 0xaf8c79, 0x889890,
        ][(r(6) * 6.999) as usize],
    );
    let roof = f
        .spec
        .roof
        .unwrap_or([0x544e60, 0x485870, 0x7e5149, 0x59626b, 0x35495d][(r(7) * 4.999) as usize]);
    let origin = vec3(lot.center.x, base, lot.center.y);
    let mut part =
        |piece, p: Vec3, size, color| place(out, piece, origin + p, size, 0., color, r(0));
    let foundation = base - lo + 0.26;
    part(
        Piece::Stone,
        vec3(0., -0.5 * foundation, 0.),
        vec3(width + 0.34, foundation, depth + 0.32),
        0x80717a,
    );
    if r(61) < f.spec.modern {
        towers::tower(f, out, origin, vec2(width, depth), face, n, landmark);
        g.light(lot.center, lot.half.length() + 2.5, -1.51);
        g.light(lot.center + Vec2::Y * (lot.half.y + 0.52) * face, 4.4, 1.32);
        return true;
    }
    let columns = ((width / 1.82).round() as u8).max(2);
    let bay = width / f32::from(columns);
    let door_side = if r(26) > 0.41 { 1. } else { -1. };
    let entry = door_side * (width - bay) * 0.5;
    let shop = -door_side * bay * 0.5;
    let z = face * depth * 0.5;
    let front = |x, y, offset: f32| vec3(x, y, z + face * offset);
    let near = origin.length() < WALK_LIMIT + 3.;
    part(
        Piece::Wall { columns, floors },
        Vec3::Y * (h * 0.5),
        vec3(width, h, depth),
        color,
    );
    let trim = [0xdeb991, 0xd2b69b, 0xe3ceb1][(r(18) * 2.999) as usize];
    if near {
        // Reserve an entire bay for the entrance. Cover the same opening
        // on narrow four-bay houses and on the wider three-bay frontages.
        let wood = [0x51303b, 0x26463e, 0x733e2f, 0x253747][(r(16) * 3.999) as usize];
        let brass = 0xd39a53;
        for k in 0..3 {
            let d = k as f32;
            part(
                Piece::Stone,
                front(entry, 0.003 - 0.124 * d, 0.17 + d * 0.26),
                vec3(1.58 + 0.12 * d, 0.18 + 0.051 * d, 0.46),
                0xb09683,
            );
        }
        part(
            Piece::Cornice,
            front(entry, 1.235, 0.045),
            vec3(bay * 0.86, 2.32, 0.094),
            wood,
        );
        // A single glazed leaf has a transom and recessed lower panels.
        part(
            Piece::Glass {
                columns: 1,
                floors: 1,
            },
            front(entry, 1.233, 0.086),
            vec3(1.08, 2.28, 0.078),
            wood,
        );
        part(
            Piece::Cornice,
            front(entry, 2.408, 0.12),
            vec3(1.41, 0.13, 0.28),
            trim,
        );
        part(
            Piece::Iron,
            front(entry, 0.168, 0.13),
            vec3(1.035, 0.087, 0.023),
            brass,
        );
        let pull = entry - door_side * 0.372;
        part(
            Piece::Iron,
            front(pull, 1.084, 0.131),
            vec3(0.073, 0.315, 0.019),
            0x745439,
        );
        part(
            Piece::Iron,
            front(pull, 1.084, 0.184),
            vec3(0.034, 0.232, 0.036),
            brass,
        );
        for s in [-1., 1.] {
            part(
                Piece::Iron,
                front(pull, 1.084 + s * 0.09, 0.16),
                vec3(0.044, 0.041, 0.07),
                brass,
            );
            part(
                Piece::Stone,
                front(entry + 0.594 * s, 1.21, 0.113),
                vec3(0.116, 2.31, 0.205),
                trim,
            );
            for c in [-1., 1.] {
                part(
                    Piece::Stone,
                    vec3(s * (width * 0.5 - 0.109), h * 0.5, c * depth * 0.5),
                    vec3(0.25, h, 0.132),
                    0xb79279,
                );
            }
        }
        // Project the wooden surrounds past the glazing. The continuous
        // transom, drip edge and stone sill stop short of the door steps.
        let span = width - bay - 0.24;
        for (piece, y, height, projection, paint) in [
            (Piece::Stone, 0.404, 0.132, 0.215, trim),
            (Piece::Iron, 0.487, 0.041, 0.139, brass),
            (Piece::Cornice, 1.905, 0.053, 0.084, wood),
            (Piece::Cornice, 2.382, 0.147, 0.142, wood),
            (Piece::Iron, 2.457, 0.024, 0.154, brass),
        ] {
            part(
                piece,
                front(shop, y, projection * 0.44),
                vec3(span, height, projection * 1.12),
                paint,
            );
        }
        for i in 0..columns - 1 {
            let center = shop + (f32::from(i) + 1. - f32::from(columns) * 0.5) * bay;
            for s in [-1., 1.] {
                part(
                    Piece::Cornice,
                    front(center + s * (0.376 * bay + 0.041), 1.408, 0.044),
                    vec3(0.087, 1.85, 0.13),
                    wood,
                );
            }
        }
        for story in 1..floors {
            let y = story as f32 * 2.84;
            part(
                Piece::Cornice,
                vec3(0., y, 0.),
                vec3(width + 0.164, 0.132, depth + 0.146),
                0xe1c3a5,
            );
            if story > 1 && story == floors - 1 {
                part(
                    Piece::Cornice,
                    Vec3::Y * (y + 0.532),
                    vec3(width + 0.31, 0.14, depth + 0.32),
                    trim,
                );
                // A shallow iron guard follows the upper sill. Keep the
                // lower gallery, awning and walking clearance intact.
                if r(78) > 0.45 && origin.length() < 58. {
                    let span = width - 0.49;
                    let iron = 0x423840;
                    for (lift, rise) in [(0.71, 0.039), (1.25, 0.061)] {
                        part(
                            Piece::Iron,
                            front(0., y + lift, 0.137),
                            vec3(span, rise, 0.043),
                            iron,
                        );
                    }
                    let bars = columns * 3;
                    for i in 0..=bars {
                        let x = span * (i as f32 / bars as f32 - 0.5);
                        part(
                            Piece::Iron,
                            front(x, y + 0.918, 0.137),
                            vec3(0.031, 0.684, 0.038),
                            iron,
                        );
                    }
                }
            } else if story % 2 == 1 && r(22) > 0.48 {
                part(
                    Piece::Cornice,
                    front(0., y + 0.562, 0.03),
                    vec3(width - 0.54, 0.137, 0.37),
                    trim,
                );
            }
        }
    }
    for (y, height, overhang) in [
        (0.14, 0.28, 0.16),
        (h - 0.31, 0.11, 0.13),
        (h - 0.035, 0.153, 0.43),
    ] {
        part(
            Piece::Cornice,
            Vec3::Y * y,
            vec3(width + overhang, height, depth + overhang),
            trim,
        );
    }
    if landmark {
        let pitch = 1.36;
        part(
            Piece::Roof,
            Vec3::Y * (h + pitch * 0.5),
            vec3(width + 0.57, pitch, depth + 0.53),
            roof,
        );
        let y = h + pitch;
        part(
            Piece::Wall {
                columns: 2,
                floors: 1,
            },
            Vec3::Y * (y + 1.21),
            vec3(3.36, 3.71, 3.36),
            0xddb179,
        );
        part(
            Piece::Cornice,
            Vec3::Y * (y + 3.),
            vec3(3.86, 0.3, 3.86),
            trim,
        );
        part(
            Piece::Spire,
            Vec3::Y * (y + 6.43),
            vec3(2.54, 6.75, 2.54),
            0x287079,
        );
        part(
            Piece::Cornice,
            Vec3::Y * (y + 10.35),
            vec3(0.13, 1.82, 0.13),
            trim,
        );
        part(
            Piece::Light,
            Vec3::Y * (y + 11.31),
            Vec3::splat(0.198),
            f.spec.lights,
        );
    } else {
        if near && floors >= 2 && r(10) > 0.28 {
            let w = width * 0.77;
            let iron = 0x392637;
            part(
                Piece::Cornice,
                front(0., 2.86, 0.),
                vec3(w, 0.144, 1.49),
                trim,
            );
            for (y, thickness) in [(3.071, 0.055), (3.849, 0.065)] {
                part(
                    Piece::Iron,
                    front(0., y, 0.69),
                    vec3(w + 0.071, thickness, 0.076),
                    iron,
                );
            }
            for s in [-1., 1.] {
                part(
                    Piece::Iron,
                    front(s * w * 0.5, 3.849, 0.345),
                    vec3(0.071, 0.069, 0.69),
                    iron,
                );
            }
            for i in -6..=6 {
                part(
                    Piece::Iron,
                    front(w * i as f32 / 12., 3.389, 0.69),
                    vec3(if i % 3 == 0 { 0.055 } else { 0.034 }, 0.938, 0.051),
                    iron,
                );
            }
        }
        if near && r(17) > 0.28 {
            // A continuous slope keeps the canopy clear of a walking body
            // and follows the same transform as its shadow and picking box.
            let canvas = [0x923b39, 0x245565, 0x465949, 0xad6339][(r(16) * 3.999) as usize];
            let (x, w) = if r(19) < 0.47 {
                (shop, width - bay - 0.16)
            } else {
                (0., width - 0.32)
            };
            for (y, height, depth, tint) in
                [(2.274, 0.153, 0.059, canvas), (2.201, 0.029, 0.07, trim)]
            {
                part(
                    Piece::Cornice,
                    front(x, y, 0.937),
                    vec3(w, height, depth),
                    tint,
                );
            }
            let bands = if r(20) < 0.44 { 9 } else { 1 };
            let strip = w / bands as f32;
            for i in 0..bands {
                let u = x - w * 0.5 + (i as f32 + 0.5) * strip;
                let tint = if i % 2 == 0 { canvas } else { 0xc8ad88 };
                let index = out.len();
                place(
                    out,
                    Piece::Cornice,
                    origin + front(u, 2.496, 0.469),
                    vec3(strip, 0.062, 0.982),
                    0.,
                    tint,
                    r(0),
                );
                out[index].transform.z_axis.y = -0.306 * face;
            }
        }
        roofs::build(
            out,
            origin + Vec3::Y * h,
            vec2(width, depth),
            face,
            floors,
            n,
            [roof, trim],
        );
    }
    g.light(lot.center, lot.half.length() + 2.5, -1.6);
    g.light(
        lot.center + Vec2::Y * (lot.half.y + 0.52) * face,
        4.31,
        1.03 + 0.66 * r(2),
    );
    true
}
pub(super) fn build(
    f: &Field,
    g: &mut Grid,
    out: &mut Vec<Instance>,
    mut lots: Vec<Lot>,
) -> Vec<Lot> {
    let s = f.site;
    banks(f, g, out, &mut lots);
    if f.spec.town == 0. && f.spec.fields.town.is_empty() {
        return lots;
    }
    let fixed = lots.len();
    let density_limit = 0.81;
    let mut style = f.spec.clone();
    for side in [-1., 1.] {
        let start = lots.len();
        let bank = |x| {
            let (z, w) = f.river(x);
            z * side + w
        };
        for j in 0..16 {
            let row = 27 * j + if side > 0. { 500 } else { 0 };
            let address = |i| row + (i + 13) as u32;
            let key = |i| f.seed.wrapping_add(address(i) * 97);
            let spire = |i| i == 2 && j == 1 && side < 0.;
            let quay = j == 0 && side < 0.;
            let inland = j as f32 * 10.47;
            let m = f.spec.modern;
            let modern = if j == 0 {
                m * m * m
            } else {
                m + 0.47 * m * (1. - m)
            };
            let mut first = -13;
            let mut end = first;
            for i in -13i32..=13 {
                let n = key(i);
                let r = |k: u32| noise(n.wrapping_add(k));
                // Keep parcel keys independent of occupancy. A seeded run
                // shares its building line, period and cross streets.
                if i == end {
                    first = i;
                    end += 3 + (noise(n ^ 1851) * 2.999) as i32;
                }
                // Survey the original grid before fitting the frontage.
                // A wider corner must not delete a boundary address.
                let survey = i as f32 * 8.25 + 1.25 + 0.51 * r(24);
                let dist = vec2(survey, bank(survey) + 8.01 + inland + 1.34 * r(25)).length();
                let density = if quay {
                    1.14
                } else if dist < 46. {
                    0.41
                } else {
                    density_limit
                };
                let landmark = spire(i);
                if dist > 108. || (!landmark && r(28) > density) {
                    continue;
                }
                let b = |k| noise(key(first) ^ k);
                let edge = |dir: i32| {
                    let next = i + dir;
                    let k = i.max(next);
                    let street = k == first || k == end;
                    let line = 1.5 + (k as f32 - 0.5) * 8.25;
                    // Even at full density some lots are always vacant.
                    // Widen the corners here or leave room for a grove.
                    let vacant = !quay
                        && (-13..=13).contains(&next)
                        && !spire(next)
                        && noise(key(next).wrapping_add(28)) > density_limit;
                    if vacant {
                        let extra = if noise(key(next) ^ 231) < 0.43 {
                            2.05
                        } else {
                            -1.17
                        };
                        line + dir as f32 * extra
                    } else if street {
                        line - dir as f32 * 1.28
                    } else {
                        // Both neighbours use the same irregular boundary.
                        line + 2.04 * (noise(key(k).wrapping_add(24)) - 0.5) - dir as f32 * 0.02
                    }
                };
                let (left, right) = (edge(-1), edge(1));
                let x = (left + right) * 0.5;
                let width = right - left;
                let depth = 6.17 + 0.28 * (width - 7.) + 0.66 * r(23);
                let half = vec2(width, depth) * 0.5;
                let setback = if j == 0 {
                    3.25 * fade(0.67, 0.95, b(132))
                } else {
                    0.
                };
                let line = bank(x) + 4.74 + 0.77 * b(132) + inland + setback;
                let mut front = line.max(bank(left).max(bank(right)) + 4.64);
                // Leave a walk past steps and awnings, also on the inside
                // of a bend where the previous street can run diagonally.
                for lot in &lots[start..] {
                    if (x - lot.center.x).abs() < half.x + lot.half.x {
                        front = front.max(side * lot.center.y + lot.half.y + 1.68);
                    }
                }
                let p = vec2(x, side * (front + half.y));
                let demand = f.town(p);
                if s.distance(p) < 8.5
                    || (landmark && demand < 0.15)
                    || (!landmark && r(28) > density * demand)
                    || lots[..fixed]
                        .iter()
                        .any(|l| ((p - l.center).abs() - l.half - half).max_element() < 0.)
                {
                    continue;
                }
                // Low waterfront terraces, then taller buildings on broad
                // inland plots. Vary storey count, keeping doors to scale.
                let era = if r(80) < 0.7 { b(813) } else { r(61) };
                style.modern = if era < modern { 1. } else { 0. };
                let height = if era >= modern {
                    0.88 + 0.38 * b(821)
                } else if j == 0 {
                    0.26 + 0.25 * b(317) + 0.13 * fade(7., 10., width)
                } else {
                    let core = fade(0.27, 0.77, value(p * 0.021, f.seed ^ 2479));
                    0.29 + (0.35 * core + 0.44 * fade(6.7, 11., width)) * demand
                };
                style.height = f.spec.height * height;
                let local = Field { spec: &style, ..*f };
                let mut lot = Lot { center: p, half };
                let mark = g.mark(out);
                if !house(&local, g, out, &lot, n, -side, landmark) {
                    // A terrace may straddle a steep slope. Keep this
                    // address if a smaller house can sit on solid ground.
                    lot.half = half.min(vec2(3.41, 2.92));
                    if !house(&local, g, out, &lot, n, -side, landmark) {
                        continue;
                    }
                }
                g.group(mark, f, out, "building", address(i) + 1, p);
                lots.push(lot);
            }
        }
    }
    walk(f, g, out, &lots);
    riparian::plant(f, g, out, &lots);
    lots
}
