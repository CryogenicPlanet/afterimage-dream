//! One townhouse. The wall is charted and carved in township.wgsl. Only what
//! stands clear of it, or breaks its outline, is a piece of its own.
use super::*;

/// What covers a Cornice, Roof or Spire. township.wgsl reads it from params.x.
pub(super) mod cover {
    pub const ZINC_HIP: f32 = 1.125;
    pub const TILE_HIP: f32 = 1.25;
    pub const SLATE: f32 = 2.;
    pub const ZINC: f32 = 3.;
    pub const DENTILS: f32 = 4.;
    pub const CANVAS: f32 = 5.;
    pub const VALANCE: f32 = 6.;
    pub const GRILLE: f32 = 7.;
    pub const BRICK: f32 = 8.;
    pub const SIGN: f32 = 9.;
    pub const LEAVES: f32 = 10.;
    pub const COPPER_SPIRE: f32 = 11.;
    pub const SLATE_SPIRE: f32 = 12.;
    pub const CLOCK: f32 = 13.;
    pub const LOUVRES: f32 = 14.;
    pub const BICYCLE: f32 = 15.;
    /// Turned stone. A bare Post is metal.
    pub const STONE: f32 = 16.;
    pub const NEON: f32 = 17.;
    pub const BILLS: f32 = 18.;
}

pub(super) struct Address {
    pub key: u32,
    /// Direction of the street along Z.
    pub face: f32,
    /// Side of a cross street along X, or 0 inside a terrace.
    pub corner: f32,
    pub quay: bool,
    pub landmark: bool,
}

/// Pieces relative to the threshold, sharing the seed of the house.
pub(super) struct Kit<'a> {
    pub out: &'a mut Vec<Instance>,
    pub origin: Vec3,
    pub seed: f32,
}
impl Kit<'_> {
    pub fn part(&mut self, piece: Piece, p: Vec3, size: Vec3, color: u32) -> &mut Instance {
        place(self.out, piece, self.origin + p, size, 0., color, self.seed);
        self.out.last_mut().unwrap()
    }
    pub fn covered(&mut self, cover: f32, p: Vec3, size: Vec3, color: u32) -> &mut Instance {
        let part = self.part(Piece::Cornice, p, size, color);
        part.course[0] = cover;
        part
    }
}

fn dim(color: u32, k: f32) -> u32 {
    (0..3).fold(0, |c, i| {
        c | ((f32::from((color >> (8 * i)) as u8) * k) as u32) << (8 * i)
    })
}

/// A caged lantern on a scrolled arm, over a door or on the corner of a lane.
pub(super) fn sconce(kit: &mut Kit, p: Vec3, face: f32, lights: u32) {
    let iron = 0x2b2a30;
    let hang = p + Vec3::Z * face * 0.44;
    kit.part(Piece::Lantern, hang, vec3(0.15, 0.27, 0.15), lights);
    kit.part(
        Piece::Spire,
        hang + Vec3::Y * 0.2,
        vec3(0.15, 0.15, 0.15),
        iron,
    );
    kit.part(
        Piece::Iron,
        hang - Vec3::Y * 0.15,
        vec3(0.18, 0.03, 0.18),
        iron,
    );
    kit.part(
        Piece::Iron,
        p + vec3(0., 0.31, face * 0.24),
        vec3(0.026, 0.03, 0.5),
        iron,
    );
    kit.part(
        Piece::Iron,
        p + vec3(0., 0.12, face * 0.02),
        vec3(0.07, 0.46, 0.05),
        iron,
    );
}

/// A hotel, a cinema or a bar spells itself out in gas, square to the street,
/// and a chemist hangs out a green cross. A lantern inside the box throws the
/// colour on the wall, the paving and the river.
fn blade(kit: &mut Kit, foot: Vec3, face: f32) {
    let word = (kit.seed * 71.3).fract() * 2.999;
    let arm = |kit: &mut Kit, y: f32| {
        kit.part(
            Piece::Iron,
            foot + vec3(0., y, face * 0.2),
            vec3(0.03, 0.03, 0.4),
            0x2b2a30,
        );
    };
    if (kit.seed * 131.).fract() < 0.14 {
        let p = foot + vec3(0., 0.75, face * 0.62);
        let green = 0x3cff8a;
        for size in [vec3(0.07, 0.62, 0.2), vec3(0.072, 0.2, 0.62)] {
            kit.part(Piece::Light, p, size, green);
        }
        kit.part(
            Piece::Lantern,
            p - Vec3::Y * 0.2,
            Vec3::splat(0.05),
            0x28b85e,
        );
        arm(kit, 0.75);
        return;
    }
    let (tall, glass, spill) = [
        (2.5, 0xff2f55, 0xe42c4a),
        (2.9, 0xffb347, 0xc07228),
        (1.5, 0x36d6e8, 0x249cb0),
    ][word as usize];
    let p = foot + vec3(0., 0.35 + tall * 0.5, face * 0.62);
    kit.covered(cover::NEON, p, vec3(0.13, tall, 0.52), glass);
    // Low in the box, or the pavement gets none of it.
    let low = vec3(p.x, foot.y + 0.52, p.z);
    kit.part(Piece::Lantern, low, vec3(0.05, 0.3, 0.05), spill);
    arm(kit, 0.6);
    arm(kit, tall + 0.1);
}

/// A wrought guard round three sides of a slab.
pub(super) fn guard(kit: &mut Kit, base: Vec3, width: f32, reach: f32, face: f32) {
    let iron = 0x26262b;
    let high = 0.94;
    let y = base + Vec3::Y * (high * 0.5);
    kit.covered(
        cover::GRILLE,
        y + Vec3::Z * face * reach,
        vec3(width, high, 0.024),
        iron,
    );
    for s in [-1., 1.] {
        kit.covered(
            cover::GRILLE,
            y + vec3(s * width * 0.5, 0., face * reach * 0.5),
            vec3(0.024, high, reach),
            iron,
        );
    }
}

pub(super) fn build(
    f: &Field,
    g: &mut Grid,
    out: &mut Vec<Instance>,
    lot: &Lot,
    at: &Address,
) -> bool {
    let face = at.face;
    let r = |i: u32| noise(at.key.wrapping_add(i));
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
    let tall = if at.landmark { 5. } else { 1.8 + 2.91 * r(1) };
    let floors = ((tall * f.spec.height).round() as u8).clamp(1, 18);
    let h = floors as f32 * 2.84;
    // The seed picks the manner of the front in facade(). Each town of its
    // own: limestone, southern render, arcaded stone, shutters, blue tile.
    let manner = (r(0) * 4.999) as usize;
    let tone = (r(6) * 3.999) as usize;
    let color = f.spec.facade.unwrap_or(
        [
            [0xd8c7a8, 0xb09c80, 0x948a7e, 0xc9b28a],
            [0xcf8f5c, 0xb96a52, 0xd9b56e, 0x9c6b5a],
            [0xb09378, 0x8d857d, 0xcdb48c, 0xa8876a],
            [0xd6b98e, 0x8fa08c, 0xc98f78, 0x7f97a6],
            [0x7298b8, 0xc9c2a4, 0x72a08a, 0xc49c54],
        ][manner][tone],
    );
    let roof = f
        .spec
        .roof
        .unwrap_or([0x545664, 0x4b5968, 0x6a5552, 0x59626b, 0x435062][(r(7) * 4.999) as usize]);
    let origin = vec3(lot.center.x, base, lot.center.y);
    let mut kit = Kit {
        out,
        origin,
        seed: r(0),
    };
    let foundation = base - lo + 0.26;
    kit.part(
        Piece::Stone,
        vec3(0., -0.5 * foundation, 0.),
        vec3(width + 0.34, foundation, depth + 0.32),
        0x80776f,
    );
    if r(61) < f.spec.modern {
        towers::tower(
            f,
            kit.out,
            origin,
            vec2(width, depth),
            face,
            at.key,
            at.landmark,
        );
        g.light(lot.center, lot.half.length() + 2.5, -1.51);
        g.light(lot.center + Vec2::Y * (lot.half.y + 0.52) * face, 4.4, 1.32);
        return true;
    }
    let columns = ((width / 1.82).round() as u8).max(2);
    let bay = width / f32::from(columns);
    let door_side = if r(26) > 0.41 { 1. } else { -1. };
    let entry = door_side * (width - bay) * 0.5;
    let shop = -door_side * bay * 0.5;
    let trade = columns > 2 && r(23) < if at.quay { 0.86 } else { 0.46 };
    let front = |x, y, offset: f32| vec3(x, y, face * (depth * 0.5 + offset));
    let near = origin.length() < WALK_LIMIT + 3.;
    kit.part(
        Piece::Wall { columns, floors },
        Vec3::Y * (h * 0.5),
        vec3(width, h, depth),
        color,
    )
    .course[0] = if face > 0. { 0.25 } else { 0.5 } + if trade { 0. } else { 0.125 };
    let trim = [0xd8c3a2, 0xcbb496, 0xdccbb0][(r(18) * 2.999) as usize];
    let iron = 0x2b2a30;
    let lit = dim(f.spec.lights, 0.44 + 0.22 * r(86));
    if near {
        // Reserve an entire bay for the entrance. Cover the same opening
        // on narrow four-bay houses and on the wider three-bay frontages.
        let wood = [0x4a2b30, 0x223c37, 0x5e3428, 0x223344][(r(16) * 3.999) as usize];
        let brass = 0xb98a4e;
        for k in 0..3 {
            let d = k as f32;
            kit.part(
                Piece::Stone,
                front(entry, 0.003 - 0.124 * d, 0.17 + d * 0.26),
                vec3(1.58 + 0.12 * d, 0.18 + 0.051 * d, 0.46),
                0xa09282,
            );
        }
        for (piece, x, y, offset, size, paint) in [
            (
                Piece::Cornice,
                entry,
                1.235,
                0.045,
                vec3(bay * 0.86, 2.32, 0.094),
                wood,
            ),
            // A glazed pair of leaves under a transom light.
            (
                Piece::Glass {
                    columns: 1,
                    floors: 1,
                },
                entry,
                1.233,
                0.086,
                vec3(1.08, 2.28, 0.078),
                wood,
            ),
            (
                Piece::Cornice,
                entry,
                2.408,
                0.12,
                vec3(1.41, 0.13, 0.28),
                trim,
            ),
            (
                Piece::Iron,
                entry,
                0.168,
                0.13,
                vec3(1.035, 0.087, 0.023),
                brass,
            ),
            (
                Piece::Iron,
                entry - door_side * 0.09,
                1.084,
                0.16,
                vec3(0.034, 0.26, 0.036),
                brass,
            ),
        ] {
            kit.part(piece, front(x, y, offset), size, paint);
        }
        for s in [-1., 1.] {
            kit.part(
                Piece::Cornice,
                front(entry + 0.594 * s, 1.21, 0.113),
                vec3(0.116, 2.31, 0.205),
                trim,
            );
        }
        if trade {
            storefront(
                &mut kit,
                &r,
                front,
                [shop, bay],
                columns,
                [wood, brass, trim],
            );
            // The window spills its light on the pavement from behind the
            // glass, where nobody can walk into the lamp. The last kind of shop
            // in facade() has its shutters down.
            let kind = ((r(0) * 41.7).fract() * 4.999) as usize;
            if at.quay && kind < 4 {
                let glow = [0x9c5f28, 0x8a6a3e, 0x9a7438, 0x6f8052][kind];
                kit.part(
                    Piece::Lantern,
                    front(shop, 1.92, -0.2),
                    Vec3::splat(0.05),
                    glow,
                );
            }
        }
        // Every street gets light from its own houses, not only the quay.
        if r(85) < if at.quay { 0.34 } else { 0.72 } {
            let x = entry - door_side * bay * 0.5;
            sconce(&mut kit, front(x, 2.46, 0.02), face, lit);
        }
        if at.quay && floors > 2 && r(87) < 0.34 {
            let side = if at.corner == 0. {
                door_side
            } else {
                -at.corner
            };
            blade(&mut kit, front(side * (width * 0.5 - 0.3), 2.84, 0.), face);
        }
        if floors > 1 {
            kit.part(
                Piece::Cornice,
                Vec3::Y * 2.84,
                vec3(width + 0.164, 0.132, depth + 0.146),
                trim,
            );
        }
        // The long balcony under the eaves is a habit of the limestone fronts.
        if floors > 3 && manner == 0 && r(78) > 0.25 {
            let y = (floors - 1) as f32 * 2.84;
            let span = width - 0.3;
            kit.part(
                Piece::Cornice,
                front(0., y, 0.24),
                vec3(span + 0.1, 0.13, 0.54),
                trim,
            );
            guard(&mut kit, front(0., y + 0.065, 0.), span, 0.47, face);
        }
    }
    kit.part(
        Piece::Cornice,
        Vec3::Y * 0.14,
        vec3(width + 0.16, 0.28, depth + 0.16),
        trim,
    );
    // The eaves step out three times: bed mould, dentils and gutter.
    kit.covered(
        cover::DENTILS,
        Vec3::Y * (h - 0.25),
        vec3(width + 0.21, 0.27, depth + 0.21),
        trim,
    );
    kit.part(
        Piece::Cornice,
        Vec3::Y * (h - 0.035),
        vec3(width + 0.43, 0.153, depth + 0.43),
        trim,
    );
    if at.landmark {
        steeple::build(&mut kit, f, vec2(width, depth), h, [roof, trim, color]);
    } else {
        if near && floors >= 2 && r(10) > 0.44 {
            balcony(&mut kit, &r, front, [width * 0.77, bay], face, trim, trade);
        }
        let turret = near && at.corner != 0. && floors >= 3 && r(90) < 0.62;
        if turret {
            let x = at.corner * (width * 0.5 - 0.22);
            tourelle(
                &mut kit,
                &r,
                front(x, 0., -0.22),
                floors,
                [color, roof, trim],
            );
        }
        roofs::build(
            kit.out,
            origin + Vec3::Y * h,
            vec2(width, depth),
            face,
            floors,
            at.key,
            [roof, trim, color],
        );
        if near && at.quay && trade {
            terrace(
                &mut kit,
                g,
                &r,
                face,
                front(shop, 0., 0.),
                [width - bay, f.bank(lot.center) - lot.half.y],
                iron,
            );
        }
    }
    g.light(lot.center, lot.half.length() + 2.5, -1.6);
    g.light(
        lot.center + Vec2::Y * (lot.half.y + 0.52) * face,
        4.31,
        1.03 + 0.66 * r(2),
    );
    true
}

/// Joinery, fascia and blind of a shop. The panes belong to the wall.
fn storefront(
    kit: &mut Kit,
    r: &impl Fn(u32) -> f32,
    front: impl Fn(f32, f32, f32) -> Vec3,
    [shop, bay]: [f32; 2],
    columns: u8,
    [wood, brass, trim]: [u32; 3],
) {
    // The continuous transom, drip edge and stone sill stop short of the
    // door steps.
    let face = front(0., 0., 1.).z - front(0., 0., 0.).z;
    let span = f32::from(columns - 1) * bay - 0.24;
    for (piece, y, height, projection, paint) in [
        (Piece::Cornice, 0.404, 0.132, 0.215, trim),
        (Piece::Iron, 0.487, 0.041, 0.139, brass),
        (Piece::Cornice, 1.905, 0.053, 0.084, wood),
        (Piece::Cornice, 2.352, 0.09, 0.142, wood),
        (Piece::Cornice, 2.765, 0.07, 0.19, wood),
    ] {
        kit.part(
            piece,
            front(shop, y, projection * 0.44),
            vec3(span, height, projection * 1.12),
            paint,
        );
    }
    kit.covered(
        cover::SIGN,
        front(shop, 2.575, 0.05),
        vec3(span - 0.05, 0.31, 0.1),
        wood,
    );
    for i in 0..columns - 1 {
        let center = shop + (f32::from(i) + 1. - f32::from(columns) * 0.5) * bay;
        for s in [-1., 1.] {
            kit.part(
                Piece::Cornice,
                front(center + s * (0.376 * bay + 0.041), 1.408, 0.044),
                vec3(0.087, 1.85, 0.13),
                wood,
            );
        }
    }
    if r(83) > 0.42 {
        // A board on an arm, square to the wall so the street can read it.
        let x = shop - (span * 0.5 + 0.02) * (shop.signum());
        kit.part(
            Piece::Iron,
            front(x, 3.52, 0.36),
            vec3(0.025, 0.028, 0.74),
            0x2b2a30,
        );
        kit.covered(
            cover::SIGN,
            front(x, 3.24, 0.43),
            vec3(0.05, 0.42, 0.56),
            wood,
        );
    }
    if r(17) > 0.36 {
        // One cloth on a frame, clear of a walking body.
        let canvas = [0x7e2f2f, 0x24485a, 0x37483a, 0x8f5a36][(r(16) * 3.999) as usize];
        let w = span + 0.1;
        kit.covered(
            cover::VALANCE,
            front(shop, 2.07, 0.957),
            vec3(w, 0.19, 0.014),
            canvas,
        );
        kit.covered(
            cover::CANVAS,
            front(shop, 2.29, 0.485),
            vec3(w, 0.022, 0.95),
            canvas,
        )
        .transform
        .z_axis
        .y = -0.26 * face;
        for s in [-1., 1.] {
            kit.part(
                Piece::Iron,
                front(shop + s * w * 0.5, 2.162, 0.485),
                vec3(0.022, 0.022, 0.95),
                0x2b2a30,
            );
        }
    }
}

fn balcony(
    kit: &mut Kit,
    r: &impl Fn(u32) -> f32,
    front: impl Fn(f32, f32, f32) -> Vec3,
    [w, bay]: [f32; 2],
    face: f32,
    trim: u32,
    trade: bool,
) {
    kit.part(
        Piece::Cornice,
        front(0., 2.875, 0.36),
        vec3(w, 0.13, 0.78),
        trim,
    );
    kit.part(
        Piece::Cornice,
        front(0., 2.79, 0.33),
        vec3(w - 0.1, 0.06, 0.68),
        trim,
    );
    guard(kit, front(0., 2.94, 0.), w - 0.08, 0.69, face);
    // Over a shop the fascia carries the slab.
    let consoles = (w / bay).round().max(2.) as u32;
    for i in (0..=consoles).filter(|_| !trade) {
        let x = (i as f32 / consoles as f32 - 0.5) * (w - 0.22);
        for (y, height, reach) in [(2.7, 0.14, 0.52), (2.56, 0.16, 0.3)] {
            kit.part(
                Piece::Cornice,
                front(x, y, reach * 0.5),
                vec3(0.15, height, reach),
                trim,
            );
        }
    }
    if r(79) > 0.38 {
        // Troughs of trailing green, hung inside the rail.
        for s in [-1., 1.] {
            let long = w * (0.2 + 0.16 * r(80 + (s > 0.) as u32));
            kit.covered(
                cover::LEAVES,
                front(s * (w - long) * 0.44, 3.17, 0.66),
                vec3(long, 0.52, 0.34),
                0x35502c,
            );
        }
    }
}

/// A round corner turret, corbelled out over the cross street.
fn tourelle(
    kit: &mut Kit,
    r: &impl Fn(u32) -> f32,
    foot: Vec3,
    floors: u8,
    [color, roof, trim]: [u32; 3],
) {
    let d = 2.05 + 0.5 * r(91);
    let rooms = floors - 1 + (r(92) > 0.5) as u8;
    let high = f32::from(rooms) * 2.84;
    let top = 2.84 + high;
    for (y, k, height) in [(2.36, 0.34, 0.3), (2.6, 0.62, 0.24), (2.79, 0.9, 0.2)] {
        kit.part(
            Piece::Post,
            foot + Vec3::Y * y,
            vec3(d * k, height, d * k),
            trim,
        )
        .course[0] = cover::STONE;
    }
    kit.part(
        Piece::Post,
        foot + Vec3::Y * (2.84 + high * 0.5),
        vec3(d, high, d),
        color,
    )
    .course = [4., f32::from(rooms) + 0.5];
    for (y, over, height) in [(2.9, 0.16, 0.12), (top - 0.2, 0.14, 0.1), (top, 0.36, 0.14)] {
        kit.part(
            Piece::Post,
            foot + Vec3::Y * y,
            vec3(d + over, height, d + over),
            trim,
        )
        .course[0] = cover::STONE;
    }
    let rise = 1.9 + 1.5 * r(93);
    let radius = d * 0.5 + 0.22;
    kit.part(
        Piece::Spire,
        foot + Vec3::Y * (top + 0.06 + rise * 0.5),
        vec3(radius, rise, radius),
        roof,
    )
    .course[0] = if r(94) > 0.6 {
        cover::COPPER_SPIRE
    } else {
        cover::SLATE_SPIRE
    };
    let tip = top + 0.06 + rise;
    kit.part(
        Piece::Post,
        foot + Vec3::Y * tip,
        vec3(0.26, 0.22, 0.26),
        0x6c7480,
    );
    kit.part(
        Piece::Spire,
        foot + Vec3::Y * (tip + 0.42),
        vec3(0.05, 0.8, 0.05),
        0x6c7480,
    );
}

/// Whatever the house has put out on the quay for the evening.
fn terrace(
    kit: &mut Kit,
    g: &Grid,
    r: &impl Fn(u32) -> f32,
    face: f32,
    center: Vec3,
    [width, pavement]: [f32; 2],
    iron: u32,
) {
    let ground = |kit: &Kit, x: f32, z: f32| {
        let p = center + vec3(x, 0., face * z);
        let y = g.sample(vec2(kit.origin.x + p.x, kit.origin.z + p.z)) - kit.origin.y;
        vec3(p.x, y, p.z)
    };
    // The trade follows the shop behind the glass in facade().
    let cafe = (kit.seed * 41.7).fract() * 4.999 < 1.;
    if cafe {
        let tables = (width / 1.7) as u32;
        // One row against the glass. Where the house stands back from the quay
        // there is room for parasols too, clear of the lane for cars and cycles.
        let shaded = if pavement > 7.2 { tables / 2 } else { 0 };
        for (n, pitch, z, shade) in [(tables, 1.62, 0.9, false), (shaded, 2.6, 2.1, true)] {
            for i in 0..n {
                let k = i + if shade { 20 } else { 0 };
                let x = (i as f32 + 0.5 - n as f32 * 0.5) * pitch + 0.3 * (r(100 + k) - 0.5);
                let p = ground(kit, x, z + 0.35 * r(104 + k));
                if shade {
                    kit.part(
                        Piece::Post,
                        p + Vec3::Y * 1.2,
                        vec3(0.045, 2.4, 0.045),
                        0x6b4a2f,
                    );
                    kit.part(
                        Piece::Spire,
                        p + Vec3::Y * 2.4,
                        vec3(1.05, 0.36, 1.05),
                        0x7e2f2f,
                    )
                    .course[0] = cover::CANVAS;
                }
                let marble = 0xb8b4ac;
                for (y, d, height, paint) in [
                    (0.02, 0.4, 0.04, iron),
                    (0.36, 0.05, 0.68, iron),
                    (0.72, 0.62, 0.03, marble),
                ] {
                    kit.part(Piece::Post, p + Vec3::Y * y, vec3(d, height, d), paint);
                }
                for s in [-1., 1.] {
                    let turn = 0.18 * (r(110 + k) - 0.5);
                    let c = p + vec3(s * (0.56 + turn), 0., turn);
                    kit.part(
                        Piece::Post,
                        c + Vec3::Y * 0.45,
                        vec3(0.39, 0.035, 0.39),
                        0x6b4a2f,
                    );
                    kit.covered(
                        cover::GRILLE,
                        c + vec3(s * 0.18, 0.66, 0.),
                        vec3(0.022, 0.42, 0.36),
                        iron,
                    );
                    for (dx, dz) in [(-0.13, -0.13), (-0.13, 0.13), (0.13, -0.13), (0.13, 0.13)] {
                        kit.part(
                            Piece::Iron,
                            c + vec3(dx, 0.22, dz),
                            vec3(0.02, 0.45, 0.02),
                            iron,
                        );
                    }
                }
            }
        }
    } else if r(98) > 0.4 {
        let x = (r(99) - 0.5) * (width - 2.2);
        let p = ground(kit, x, 0.42);
        kit.covered(
            cover::BICYCLE,
            p + Vec3::Y * 0.52,
            vec3(1.72, 1.04, 0.03),
            [0x2f5148, 0x6b2a26, 0x24303f][(r(97) * 2.999) as usize],
        );
    }
}
