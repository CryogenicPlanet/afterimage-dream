//! Recessed masonry for the uninhabited stretches of a deck. In a bay's
//! local frame X follows the frontage, Y is up and +Z faces the valley.
use super::*;
use Piece::{Cornice, Iron, Lantern, Stone};

pub(super) const URBAN: f32 = 0.27;
pub(super) const SKIN: f32 = 0.037;

pub(super) fn inset(f: &Field) -> f32 {
    let l = f.spec;
    let s = f.site;
    // On a cleared level plot, keep a single-storey podium as one solid.
    // Shallow galleries get a stepped sill. Taller decks need buttresses.
    let bare = l.town == 0.
        && l.forest == 0.
        && l.river == 0.
        && l.relief == 0.
        && l.fields == Fields::default()
        && l.brushes.is_empty();
    let podium = (STOREY..2. * STOREY).contains(&s.drop);
    if s.half.min_element() < 1.8 || (bare && podium && s.corridor.is_none()) {
        return SKIN;
    }
    // A district painted away from the site should leave the hotel alone.
    let rural = if l.fields.town.is_empty() {
        l.town < URBAN
    } else {
        [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
            .into_iter()
            .any(|n| {
                let span = n.perp() * s.half;
                let steps = span.length().ceil() as i32;
                (-steps..=steps).any(|i| {
                    f.town(s.center + n * s.half + span * (i as f32 / steps as f32)) < URBAN
                })
            })
    };
    if !rural {
        return SKIN;
    }
    (s.drop * 0.147)
        .clamp(0.32, 1.82)
        .min(s.half.min_element() * 0.31)
}

struct Face<'a> {
    out: &'a mut Vec<Instance>,
    frame: Mat4,
    rear: f32,
    key: u32,
}

impl Face<'_> {
    fn put(&mut self, piece: Piece, matrix: Mat4, color: u32) {
        self.out.push(Instance {
            piece,
            transform: self.frame * matrix,
            color,
            seed: noise(self.key),
            course: [0.; 2],
            motion: [0.; 4],
        });
    }
    fn strip(&mut self, piece: Piece, x: f32, width: f32, y: [f32; 2], front: f32, color: u32) {
        let back = match piece {
            Iron | Lantern | Piece::Wall { .. } => front - 0.1,
            // Mouldings sink into the masonry just behind them.
            Cornice => (front - 1.04).max(self.rear - 0.06),
            _ => self.rear - 0.06,
        };
        let size = vec3(width, y[1] - y[0], front - back);
        let p = vec3(x, (y[0] + y[1]) * 0.5, (front + back) * 0.5);
        self.put(
            piece,
            Mat4::from_scale_rotation_translation(size, Quat::IDENTITY, p),
            color,
        );
    }

    // The underside follows the actual chord. Shear its backing vertically
    // to meet the beam, then lay the lighter voussoir normal to the chord.
    fn arch(&mut self, r: f32, rise: f32, spring: f32) {
        let n = if r > 1.85 { 13 } else { 9 };
        let point = |i: u32| {
            let (s, c) = (std::f32::consts::PI * (i as f32 / n as f32 - 0.5)).sin_cos();
            vec2(r * s, spring + rise * c)
        };
        let face = self.rear * 0.22;
        let lay = |p: Vec2, u: Vec2, v: Vec2, back: f32, front: f32| {
            Mat4::from_cols(
                u.extend(0.).extend(0.),
                v.extend(0.).extend(0.),
                (Vec3::Z * (front - back)).extend(0.),
                p.extend((front + back) * 0.5).extend(1.),
            )
        };
        for j in 0..n {
            let (a, b) = (point(j), point(j + 1));
            let mid = (a + b) * 0.5;
            let d = b - a;
            let h = Vec2::Y * (-0.32 - a.y.max(b.y));
            self.put(
                Stone,
                lay(mid + h * 0.5, d, h, self.rear - 0.06, face),
                0xb5a08a,
            );
            let key = j == n / 2;
            let stone = noise(self.key ^ (291 + j));
            let colors = [0xd0b696, 0xe0c9a9, 0xd9bea0, 0xead0aa];
            let tint = if key {
                0xf8deaf
            } else {
                colors[(stone * 3.99) as usize]
            };
            let normal = d.perp().normalize();
            let band = normal * (r * 0.142).min(0.42) * if key { 1.33 } else { 1. };
            let center = mid + band * 0.5 - normal * if key { 0.069 } else { 0.048 };
            let reach = if key { 0.117 } else { 0.052 + stone * 0.022 };
            self.put(
                Cornice,
                lay(center, d * 1.14, band, face - 0.08, reach),
                tint,
            );
        }
    }

    // A backlit bronze grille in the shadow wall. Post diameters are
    // measured across local X/Z. The fitting is embedded in its hub.
    fn rose(&mut self, y: f32, radius: f32, lamp: u32) {
        let mut centered = |piece, size, rotation, depth, color| {
            let p = vec3(0., y, self.rear + depth);
            self.put(
                piece,
                Mat4::from_scale_rotation_translation(size, rotation, p),
                color,
            );
        };
        for (ratio, d, color) in [(1., 0.075, 0x997953), (0.82, 0.113, 0x201e28)] {
            let w = 2. * radius * ratio;
            centered(
                Piece::Post,
                vec3(w, 2. * d, w),
                Quat::from_rotation_x(std::f32::consts::FRAC_PI_2),
                0.,
                color,
            );
        }
        for i in 0..4 {
            let angle = std::f32::consts::FRAC_PI_4 * i as f32;
            centered(
                Iron,
                vec3(0.046, radius * 1.68, 0.04),
                Quat::from_rotation_z(angle),
                0.117,
                0x886e51,
            );
        }
        self.strip(
            Iron,
            0.,
            0.323,
            [y - 0.244, y + 0.244],
            self.rear + 0.182,
            0x584537,
        );
        self.strip(
            Lantern,
            0.,
            0.217,
            [y - 0.163, y + 0.163],
            self.rear + 0.223,
            lamp,
        );
    }

    fn fern(&mut self, root: Vec3, size: Vec3, angle: f32, tint: u32) {
        // The fern ribs in understory::fern start 83 mm below mesh zero.
        let rotation = Quat::from_rotation_z(angle);
        let origin = root + rotation * Vec3::Y * (0.083 * size.y);
        self.put(
            Piece::Reed(1),
            Mat4::from_scale_rotation_translation(size, rotation, origin),
            tint,
        );
    }

    // Plant the same fern mesh as the understory, with its rib anchored
    // under the impost. Even at full wind the tips stay inside the setback.
    fn plants(&mut self, f: &Field, r: f32, spring: f32, high: f32) {
        for sign in [-1., 1.] {
            let k = self.key ^ if sign > 0. { 71 } else { 521 };
            let p = self.frame.transform_point3(vec3(sign * r, spring, 0.));
            let bank = vec2(p.x, p.z);
            let damp = fade(24., 4., f.bank(bank));
            let cover = f.forest(bank) * (0.44 + 0.31 * damp);
            if noise(k) >= cover {
                continue;
            }
            let canopy = (1.31 + 1.06 * noise(k ^ 11)).min(spring - high - 0.84);
            let depth = (self.rear * 0.22 + 0.04).min(-0.153);
            // On a damp bank some colonies climb back up from the toe.
            if noise(k ^ 445) < damp && spring - high > 3.1 {
                let toe = (self.rear + 0.456).min(self.rear * 0.22 - 0.13);
                let root = vec3(sign * (r - 0.27), high + 0.605, toe);
                let size = vec3(0.96, 1.53, 0.23);
                self.fern(root, size, sign * 0.26, f.spec.leaves);
            }
            for (j, scale) in [1., 0.66].into_iter().enumerate() {
                let t = noise(k ^ (17 + 20 * j as u32));
                let size = vec3(0.58 + t * 0.4, canopy * scale, 0.18);
                let angle = std::f32::consts::PI + t * 0.73 - 0.365;
                let root = vec3(sign * (r - 0.08), spring - 0.035, depth - 0.21 * j as f32);
                self.fern(root, size, angle, f.spec.leaves);
            }
        }
    }

    fn wall(&mut self, f: &Field, bay: Bay, r: f32, spring: f32, rise: f32, grade: [f32; 2]) {
        let Bay { p, index, .. } = bay;
        let [foot, high] = grade;
        let z = self.rear;
        let y = spring + 0.085;
        let tone = if noise(self.key) > 0.52 {
            0x776e64
        } else {
            0x796d6c
        };
        self.strip(
            Stone,
            0.,
            2. * r + 0.04,
            [foot, spring - 0.12],
            z + 0.18,
            tone,
        );
        self.strip(
            Cornice,
            0.,
            2. * r + 0.05,
            [spring - 0.17, spring - 0.075],
            z + 0.225,
            0x594a43,
        );
        self.strip(
            Stone,
            0.,
            2. * r + 0.08,
            [spring - 0.09, y],
            z + 0.31,
            0xb39c81,
        );
        for sign in [-1., 1.] {
            self.strip(
                Stone,
                sign * (r - 0.17),
                0.37,
                [foot, spring - 0.16],
                z + 0.41,
                0x988877,
            );
        }
        if index % 3 == 1 {
            self.rose(y + rise * 0.418, (rise * 0.29).min(0.77), f.spec.lights);
        } else if f.town(p) > 0.084 && high + 4.33 < spring && noise(self.key ^ 874) < 0.69 {
            let sill = high + 0.93;
            let width = (2. * r - 1.03).min(3.54);
            let windows = Piece::Wall {
                columns: 2,
                floors: 1,
            };
            self.strip(
                windows,
                0.,
                width,
                [sill, sill + STOREY],
                z + 0.242,
                f.spec.facade.unwrap_or(0xa88a74),
            );
            self.strip(
                Cornice,
                0.,
                width + 0.22,
                [sill - 0.129, sill + 0.022],
                z + 0.39,
                0xc7ad8c,
            );
            self.strip(
                Stone,
                0.,
                width + 0.08,
                [sill + STOREY - 0.01, sill + STOREY + 0.15],
                z + 0.34,
                0xa99483,
            );
        } else if index % 3 == 0 && high + 2.42 < spring {
            // Narrow, barred air vents above the dry course.
            let y = high + 0.99;
            self.strip(Iron, 0., 1.13, [y, y + 0.68], z + 0.22, 0x302a2b);
            for x in [-0.633, 0.633] {
                self.strip(Stone, x, 0.16, [y, y + 0.68], z + 0.39, 0xa08a73);
            }
            for k in -2..=2 {
                self.strip(
                    Iron,
                    k as f32 * 0.19,
                    0.038,
                    [y - 0.01, y + 0.69],
                    z + 0.308,
                    0x997854,
                );
            }
            self.strip(Iron, 0., 1.14, [y + 0.303, y + 0.352], z + 0.325, 0x8f714f);
            self.strip(Stone, 0., 1.52, [y - 0.148, y + 0.024], z + 0.435, 0xb0947d);
            self.strip(
                Cornice,
                0.,
                1.56,
                [y + 0.669, y + 0.814],
                z + 0.48,
                0xc8b094,
            );
        }
        self.plants(f, r, spring, high);
    }
}

#[derive(Clone, Copy)]
pub(super) struct Bay {
    pub normal: Vec2,
    pub p: Vec2,
    pub pitch: f32,
    pub inset: f32,
    pub key: u32,
    pub index: u32,
}

pub(super) fn bay(f: &Field, g: &mut Grid, out: &mut Vec<Instance>, bay: Bay) {
    let Bay {
        normal,
        p,
        pitch,
        inset,
        key,
        index,
    } = bay;
    let n = vec3(normal.x, 0., normal.y);
    let u = Vec3::Y.cross(n);
    let axis = vec2(u.x, u.z).abs();
    let frame = Mat4::from_cols(
        u.extend(0.),
        Vec3::Y.extend(0.),
        n.extend(0.),
        vec3(p.x, 0., p.y).extend(1.),
    );
    let mut face = Face {
        out,
        frame,
        rear: -inset,
        key,
    };
    let half = pitch * 0.5;
    // The host numbers bays along the positive world axis on both sides.
    let left = -half * (u.x + u.z);
    let (lo, hi) = g.span(
        p - normal * inset * 0.5,
        axis * half + normal.abs() * (inset * 0.5 + 0.15),
    );
    let foot = lo.min(-0.31) - 0.22;
    let mut high = hi.max(f.sea);
    // The track bed is a second, higher grade along one platform face.
    if let Some([x, w, bed]) = f.site.corridor
        && (p.x - x).abs() < w + axis.x * half
    {
        high = high.max(bed + 0.021);
    }
    let tint = f.spec.facade.unwrap_or(if noise(key) > 0.46 {
        0xc6b196
    } else {
        0xbca58c
    });
    let web = (pitch * 0.215).min(1.61);
    let r = half - web * 0.5;
    let crown = if f.site.corridor.is_some() {
        -1.31
    } else {
        -1.45
    };
    // Keep the spring above the highest triangle. At full rise a
    // single chord drops at most 72cm behind the 76cm head beam.
    let rise = (r * 0.94).min(2.96).min(-high + crown - 0.74);
    let spring = crown - rise;
    if rise < 0.56 || r < 0.92 {
        face.strip(Stone, 0., pitch, [foot, -0.206], -0.073, tint);
        if index > 0 && high < -0.55 {
            face.strip(Stone, left, 0.439, [foot, -0.24], 0.015, 0x9c806a);
            face.strip(Cornice, left, 0.539, [-0.486, -0.28], 0.103, 0xc5a685);
        }
        if high < -0.82 {
            face.strip(Cornice, 0., pitch, [-0.56, -0.48], 0.019, 0xe2cfb5);
        }
        return;
    }
    face.arch(r, rise, spring);
    face.strip(Stone, 0., pitch, [-1.08, -0.23], -0.075, tint);
    face.strip(Cornice, 0., pitch, [-0.86, -0.79], 0.022, 0x654839);
    face.strip(Cornice, 0., pitch, [-0.78, -0.68], 0.081, 0xe1bc8c);
    let reach = -inset * 0.22;
    for sign in [-1., 1.] {
        let x = sign * (half - web * 0.25);
        face.strip(Stone, x, web * 0.5, [foot, -0.94], reach - 0.006, tint);
        face.strip(
            Cornice,
            x - sign * 0.075,
            web * 0.5 + 0.15,
            [spring - 0.16, spring + 0.05],
            0.105,
            0xe2c69b,
        );
        face.strip(
            Cornice,
            x - sign * 0.035,
            web * 0.5 + 0.07,
            [spring - 0.245, spring - 0.158],
            0.068,
            0x896851,
        );
    }
    if high < spring - 1.4 {
        if inset > 0.69 && rise > 1.55 {
            face.wall(f, bay, r, spring, rise, [foot, high]);
        }
        face.strip(
            Stone,
            0.,
            pitch,
            [foot, high + 0.54],
            reach - 0.17,
            0x887b70,
        );
        face.strip(
            Cornice,
            0.,
            pitch,
            [high + 0.50, high + 0.635],
            reach - 0.095,
            0xb39880,
        );
    }
    if index == 0 {
        return;
    }
    let pier = p - half * axis;
    let grade = g.sample(pier + normal * 0.1);
    let (lo, hi) = g.span(pier, axis * web * 0.5 + normal.abs() * 0.15);
    let base = lo.min(-0.31) - 0.2;
    let shaft = web * 0.61;
    face.strip(Stone, left, shaft, [base, -0.254], 0.027, 0xd4bfa2);
    face.strip(
        Stone,
        left,
        shaft * 0.67,
        [base, spring - 0.177],
        0.064,
        0xc3af99,
    );
    face.strip(
        Cornice,
        left,
        shaft + 0.23,
        [-0.71, -0.305],
        0.131,
        0xe4c9a2,
    );
    if hi.max(f.sea) < spring - 1.8 {
        let plinth = (grade + 1.08).min(spring - 1.03);
        face.strip(Stone, left, shaft + 0.35, [base, plinth], 0.119, 0xa28c79);
        face.strip(
            Cornice,
            left,
            shaft + 0.4,
            [plinth - 0.049, plinth + 0.14],
            0.143,
            0xd7b78d,
        );
        if index % 3 == 2
            && grade > f.sea + 0.12
            && grade + 2.27 > hi + 0.62
            && grade + 2.92 < spring
        {
            let y = grade + 2.27;
            face.strip(Iron, left, 0.3, [y - 0.44, y + 0.42], 0.098, 0x483331);
            face.strip(
                Lantern,
                left,
                0.187,
                [y - 0.27, y + 0.27],
                0.146,
                f.spec.lights,
            );
            g.light(pier + normal * 0.29, 3.38, 1.07);
        }
    }
}
