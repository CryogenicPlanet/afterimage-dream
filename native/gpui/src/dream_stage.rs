//! Outdoor memory stages share a foundation, playable extent and balustrade.
//! The cast and movable objects are supplied by the room recipe.
use super::*;
use crate::memory::{Hall, World};

const SLATE: Paint = Paint::new(0x1e2431, 0.26, 0.15, 0., 1.);
const ALABASTER: Paint = Paint::new(0xdac2ac, 0.26, 0.07, 0., 1.);
const GLOW: Paint = Paint::new(0xffdc99, 0.22, 0.3, 3.5, 4.);
impl Hotel {
    pub(super) fn keepsake(&mut self, p: Vec2) {
        let foot = xz(p, 0.);
        self.solid(p.x, p.y, 0.48, 0.96, 0.48);
        for (r, h, y, m) in [
            (0.32, 0.065, 0.035, SLATE),
            (0.27, 0.023, 0.077, GOLD),
            (0.18, 0.74, 0.45, SLATE),
            (0.19, 0.025, 0.81, BRONZE),
            (0.25, 0.085, 0.86, SLATE),
            (0.30, 0.05, 0.92, GOLD),
            (0.215, 0.008, 0.949, SLATE),
        ] {
            self.room.disc(foot + Vec3::Y * y, r, h, m);
        }
        for i in 0..12 {
            let (s, c) = (TAU * i as f32 / 12.).sin_cos();
            self.room
                .disc(foot + vec3(s * 0.18, 0.45, c * 0.18), 0.012, 0.7, BRONZE);
        }
        // Real local fill so the highlight travels across a polished object
        // when you circle it. A billboard here would occlude it at arm’s length.
        self.lamp(
            foot + vec3(-0.42, 1.93, 0.56),
            vec3(0.9, 0.71, 0.48),
            Vec3::ZERO,
            2.15,
            0.62,
        );
        self.lamp(
            foot + vec3(0.31, 1.14, -0.44),
            vec3(0.22, 0.45, 0.74),
            Vec3::ZERO,
            1.66,
            0.4,
        );
        self.room.shade(foot + Vec3::Y * 0.012, 1.4, 1.4);
    }
    pub(super) fn pavilion_dream(&mut self, world: &World) {
        let half = vec2(6.6, 9.6);
        self.site = Some(dream_scenery::vista::Site::new(Vec2::ZERO, half, 3.5));
        let board = world.hall == Hall::Board;
        let surface = match world.hall {
            Hall::Chapel => Paint::new(0x482335, 0.22, 0.05, 0., 1.),
            Hall::Orchard => Paint::new(0x49665c, 0.57, 0., 0., 1.),
            _ => SLATE,
        };
        self.fixture("floor", Vec3::ZERO, Access::Finish, |h| {
            h.room.block(
                vec3(0., -0.63, 0.),
                vec3(2. * half.x, 1.24, 2. * half.y),
                surface,
            );
            for x in -4..4 {
                for z in -6..6 {
                    let p = vec3(x as f32 * 1.6 + 0.8, -0.015, z as f32 * 1.6 + 0.8);
                    h.room.block(
                        p,
                        vec3(1.592, 0.03, 1.592),
                        if board && (x + z) % 2 == 0 {
                            ALABASTER
                        } else {
                            surface
                        },
                    );
                }
            }
        });
        for a in [-1., 1.] {
            for (start, end, n) in [
                (vec3(-6.18, 0., 9.18 * a), vec3(6.18, 0., 9.18 * a), 8),
                (vec3(6.18 * a, 0., -9.18), vec3(6.18 * a, 0., 9.18), 12),
            ] {
                if world.hall != Hall::Meridian {
                    for i in 0..=n {
                        let p = start.lerp(end, i as f32 / n as f32);
                        self.room.disc(p + Vec3::Y * 0.48, 0.042, 0.96, BRONZE);
                        self.room.oval(p + Vec3::Y * 0.974, Vec3::splat(0.06), GOLD);
                    }
                    for y in [0.33, 0.83, 0.92] {
                        self.room
                            .rod(start + Vec3::Y * y, end + Vec3::Y * y, 0.024, GOLD);
                    }
                }
            }
        }
        match world.hall {
            Hall::Meridian => self.meridian(),
            Hall::Recital => self.recital(),
            Hall::Board => self.endgame(),
            Hall::Chapel => self.vow(),
            Hall::MotorCourt => self.garage(),
            Hall::Orchard => self.bower(),
            Hall::Tracks | Hall::Gallery => unreachable!("specialized floor"),
        }
    }
    fn vow(&mut self) {
        for z in -3..=3 {
            let z = z as f32 * 3.;
            for s in [-1., 1.] {
                let p = vec3(6.3 * s, 0., z);
                self.room.disc(p + Vec3::Y * 2.4, 0.16, 4.8, ALABASTER);
                for y in [0.15, 0.36, 4.54, 4.72] {
                    self.room.disc(p + Vec3::Y * y, 0.23, 0.09, GOLD);
                }
                for j in 0..18 {
                    let point = |i: i32| {
                        let t = i as f32 / 18.;
                        vec3(s * 6.3 * (1. - t * t), 4.8 + 5.9 * t, z)
                    };
                    self.room.rod(point(j), point(j + 1), 0.12, ALABASTER);
                    self.room.rod(
                        point(j) + Vec3::Z * 0.117,
                        point(j + 1) + Vec3::Z * 0.117,
                        0.024,
                        GOLD,
                    );
                }
                if z.abs() < 6. {
                    self.light(p + vec3(-0.35 * s, 1.7, 0.), 1.54);
                }
            }
            self.room
                .rod(vec3(0., 10.7, z), vec3(0., 6.2, z), 0.015, GOLD);
            self.room.asset("chandelier", 0, at(vec3(0., 5., z), 0.));
        }
    }
    fn endgame(&mut self) {
        for side in [-1., 1.] {
            let finish = if side > 0. { SLATE } else { ALABASTER };
            for (i, (kind, height)) in [
                ("rook", 2.25),
                ("pawn", 1.24),
                ("king", 2.8),
                ("queen", 2.52),
                ("pawn", 1.24),
                ("rook", 2.25),
            ]
            .into_iter()
            .enumerate()
            {
                let p = vec3(5.12 * side, 0., 3. * i as f32 - 7.5);
                self.fixture(kind, p, Access::Movable, |h| {
                    let base = if kind == "pawn" { 0.48 } else { 0.61 };
                    h.room.put(
                        Shape::Baluster,
                        transform(
                            p + Vec3::Y * (height * 0.5),
                            vec3(base, height, base),
                            Quat::IDENTITY,
                        ),
                        finish,
                    );
                    h.room.shade(p + Vec3::Y * 0.008, base * 2.6, base * 2.6);
                    h.room
                        .disc(p + Vec3::Y * (height * 0.13), base * 0.9, 0.035, GOLD);
                    let q = p + Vec3::Y * height;
                    h.room.disc(q, 0.69 * base, 0.045, GOLD);
                    let cap = match kind {
                        "rook" => {
                            h.room.disc(q + Vec3::Y * 0.19, 0.52, 0.36, finish);
                            h.room.disc(q + Vec3::Y * 0.37, 0.56, 0.066, finish);
                            for j in 0..8 {
                                let a = TAU * (j as f32) / 8.;
                                h.room.put(
                                    Shape::Block,
                                    at(q, a)
                                        * transform(
                                            vec3(0., 0.5, 0.46),
                                            vec3(0.235, 0.21, 0.19),
                                            Quat::IDENTITY,
                                        ),
                                    finish,
                                );
                            }
                            0.61
                        }
                        "king" | "queen" => {
                            h.room
                                .oval(q + Vec3::Y * 0.25, vec3(0.39, 0.34, 0.39), finish);
                            for j in 0..10 {
                                let (s, c) = (TAU * (j as f32) / 10.).sin_cos();
                                let n = vec3(s, 0., c);
                                let tip = q + Vec3::Y * 0.57 + n * 0.46;
                                h.room.rod(q + n * 0.26, tip, 0.054, finish);
                                h.room.oval(tip, Vec3::splat(0.067), GOLD);
                            }
                            if kind == "king" {
                                h.room
                                    .block(q + Vec3::Y * 0.83, vec3(0.134, 0.64, 0.134), finish);
                                h.room
                                    .block(q + Vec3::Y * 0.92, vec3(0.52, 0.136, 0.134), finish);
                                1.15
                            } else {
                                h.room.oval(q + Vec3::Y * 0.63, Vec3::splat(0.127), GOLD);
                                0.76
                            }
                        }
                        _ => {
                            h.room.oval(q + Vec3::Y * 0.26, Vec3::splat(0.39), finish);
                            0.65
                        }
                    };
                    h.solid(p.x, p.z, 2. * base, height + cap, 2. * base);
                });
                if i % 3 == 1 {
                    self.lamp(
                        p + vec3(-0.96 * side, height, 0.),
                        vec3(1.2, 0.56, 0.3),
                        Vec3::ZERO,
                        4.3,
                        0.68,
                    );
                }
            }
        }
    }
    fn garage(&mut self) {
        let strip = Paint::new(0x79ecff, 0.34, 0., 2.25, 4.);
        for z in -4..=4 {
            let z = z as f32 * 2.22;
            self.room
                .block(vec3(0., 5.3, z), vec3(12.86, 0.28, 0.24), SLATE);
            for s in [-1., 1.] {
                self.room
                    .block(vec3(s * 6.31, 2.57, z), vec3(0.24, 5.28, 0.26), SLATE);
                self.room
                    .block(vec3(s * 3.6, 5.12, z), vec3(4.16, 0.08, 0.07), strip);
                self.room.block(
                    vec3(s * 1.97, 0.005, z),
                    vec3(0.058, 0.009, 1.48),
                    ALABASTER,
                );
                if z.abs() <= 2.3 {
                    self.lamp(
                        vec3(s * 3.52, 4.97, z),
                        vec3(0.68, 1.42, 1.7),
                        -Vec3::Y,
                        6.,
                        0.5,
                    );
                }
            }
        }
        self.room
            .block(vec3(0., 5.56, 0.), vec3(13.18, 0.25, 19.16), SLATE);
    }
    fn bower(&mut self) {
        const SPAN: f32 = 5.64;
        for z in [-8., 0., 8.] {
            for side in [-1., 1.] {
                let foot = vec3(side * SPAN, 0., z);
                self.fixture("column", foot, Access::Finish, |h| {
                    h.solid(foot.x, foot.z, 0.58, 4.13, 0.58);
                    h.room.disc(foot + Vec3::Y * 2., 0.143, 4., ALABASTER);
                    for (r, y, height, paint) in [
                        (0.35, 0.16, 0.32, SLATE),
                        (0.31, 0.34, 0.09, GOLD),
                        (0.24, 0.44, 0.17, BRONZE),
                        (0.23, 3.74, 0.14, GOLD),
                        (0.34, 3.9, 0.19, BRONZE),
                    ] {
                        h.room.disc(foot + Vec3::Y * y, r, height, paint);
                    }
                    for i in 0..10 {
                        let (s, c) = (TAU * i as f32 / 10.).sin_cos();
                        h.room
                            .disc(foot + vec3(s * 0.14, 2.1, c * 0.14), 0.021, 3.25, BRONZE);
                    }
                    for edge in [-0.105, 0.105] {
                        h.room.rod(
                            foot + vec3(0., 2.69, edge),
                            foot + vec3(-side * 1.81, 5.12, edge),
                            0.044,
                            GOLD,
                        );
                    }
                });
                self.lamp(
                    foot + vec3(-0.36 * side, 1.57, 0.),
                    vec3(1.32, 0.68, 0.37),
                    Vec3::ZERO,
                    4.55,
                    0.54,
                );
            }
            let curve = |i: usize| {
                let u = i as f32 / 32.;
                vec3((1. - 2. * u) * SPAN, 3.98 + 2.07 * (u * PI).sin(), z)
            };
            for i in 0..=32 {
                let p = curve(i);
                if i < 32 {
                    for edge in [-0.105, 0.105] {
                        let d = Vec3::Z * edge;
                        self.room.rod(p + d, curve(i + 1) + d, 0.048, BRONZE);
                    }
                }
                self.room
                    .rod(p - Vec3::Z * 0.134, p + Vec3::Z * 0.134, 0.024, GOLD);
                self.room.flowers(at(p, i as f32 * 2.4), 0.39, 18, i);
                if i % 4 == 0 && i > 0 && i < 32 {
                    let q = p - Vec3::Y * (0.55 + (i as f32 * 0.7).sin().abs() * 0.46);
                    self.room.rod(p, q, 0.014, GOLD);
                    self.room.disc(q, 0.105, 0.08, BRONZE);
                    self.room
                        .oval(q - Vec3::Y * 0.15, vec3(0.082, 0.15, 0.082), GLOW);
                }
            }
        }
    }

    fn enamel_sign(
        &mut self,
        style: f32,
        variant: u32,
        p: Vec3,
        yaw: f32,
        width: f32,
        height: f32,
    ) {
        let root = at(p, yaw);
        self.room.put(
            Shape::Block,
            root * transform(
                vec3(0., 0., -0.016),
                vec3(width + 0.036, height + 0.036, 0.026),
                Quat::IDENTITY,
            ),
            BRONZE,
        );
        let code = match variant {
            0 => 0xffffff,
            1 => 0x808080,
            _ => 0x202020,
        };
        self.room.put(
            Shape::Plane,
            root * transform(
                Vec3::ZERO,
                vec3(width, 1., height),
                Quat::from_rotation_x(FRAC_PI_2),
            ),
            Paint::new(code, 0.30, 0.08, 0., style),
        );
    }

    fn contact_shadow(&mut self, p: Vec3, w: f32, d: f32, yaw: f32, alpha: f32) {
        self.room.put(
            Shape::Plane,
            transform(
                vec3(p.x, 0.004, p.z),
                vec3(w, 1., d),
                Quat::from_rotation_y(yaw),
            ),
            SHADOW.alpha(alpha),
        );
    }

    fn dust_pool(
        &mut self,
        center: Vec3,
        radius: f32,
        height: f32,
        count: usize,
        tint: Vec3,
        seed: usize,
    ) {
        for i in 0..count {
            let k = seed + i * 11;
            let a = hash(k) * TAU;
            let r = radius * hash(k + 1).sqrt();
            let y = center.y + (hash(k + 2) - 0.35) * height;
            let p = vec3(center.x + a.sin() * r, y.max(0.18), center.z + a.cos() * r);
            let brightness = 0.55 + 0.78 * hash(k + 3);
            let size = -(0.009 + 0.009 * hash(k + 4));
            let mut mote = LightPoint::new(p, tint * brightness, size);
            mote.pos[3] = 0.625;
            self.bulbs.push(mote);
        }
    }

    pub(super) fn dress_station(&mut self) {
        self.asset("platform_set", self.seed, Mat4::IDENTITY);
        // Readable departure timetable board inside the west concourse kiosk.
        self.enamel_sign(58., 0, vec3(-6.292, 1.48, -0.82), FRAC_PI_2, 1.28, 0.98);
        // Distinct station enamel plaques along the west bays so no two signs repeat in one view.
        for (z, style, variant) in [(-6.0, 59., 0), (-2.0, 57., 2), (2.0, 59., 1)] {
            self.enamel_sign(style, variant, vec3(-6.86, 3.42, z), FRAC_PI_2, 1.56, 0.32);
        }
        // Baggage & mail plaque beside the porter's bell desk, plus one double-sided
        // hanging concourse sign (PLATFORM 4 / ALPINE LINE).
        self.enamel_sign(57., 1, vec3(-6.88, 2.28, 4.48), FRAC_PI_2, 1.06, 0.22);
        self.enamel_sign(57., 0, vec3(-4.25, 3.58, -1.98), 0., 1.38, 0.29);
        self.enamel_sign(59., 1, vec3(-4.25, 3.58, -2.02), PI, 1.38, 0.29);
        // Grounded contact shadows beneath every station prop, bench, trolley & luggage group.
        for (x, z, w, d, yaw, a) in [
            (-5.85, 2.85, 1.28, 1.88, 0.18, 0.72),
            (-5.68, -6.82, 1.28, 1.88, -0.14, 0.72),
            (-6.34, -0.82, 1.75, 0.65, FRAC_PI_2, 0.68),
            (-6.36, -3.52, 0.78, 0.78, 0., 0.66),
            (-6.36, 3.72, 0.78, 0.78, 0., 0.66),
            (-6.06, 4.48, 1.48, 0.96, FRAC_PI_2, 0.68),
            (-6.18, -2.20, 1.98, 0.94, FRAC_PI_2, 0.70),
            (-6.18, 8.10, 1.98, 0.94, FRAC_PI_2, 0.70),
            (-5.99, -9.10, 1.98, 0.94, FRAC_PI_2, 0.70),
            (-2.00, 3.42, 1.25, 1.25, 0., 0.56),
            (-0.42, 4.65, 0.72, 0.72, 0., 0.58),
            (-4.15, -1.45, 0.68, 0.68, 0., 0.62),
            (0.99, -1.47, 1.38, 0.72, -1.29, 0.58),
            (0.65, -5.06, 0.92, 0.68, -0.49, 0.64),
            (1.34, -4.84, 0.92, 0.68, -0.84, 0.64),
            (0.36, -4.68, 0.42, 0.42, 0., 0.52),
            (-5.84, 1.51, 0.88, 0.66, 0.77, 0.64),
            (-5.67, 9.77, 0.88, 0.66, 0.94, 0.64),
            (-5.99, -4.71, 1.65, 1.65, 0., 0.62),
            (-6.11, 0.48, 1.65, 1.65, 0., 0.62),
        ] {
            self.contact_shadow(vec3(x, 0., z), w, d, yaw, a);
        }
        // Subtle under-body shadow along the rail lip beneath the heavy carriage steps.
        self.contact_shadow(vec3(2.38, 0., -3.1), 0.72, 15.8, 0., 0.42);
        // Warm pools tied directly to visible practical sources on the platform.
        // Hooded timetable lamp casting warm amber across the board and adjacent bench.
        self.lamp(
            vec3(-6.02, 1.98, -0.82),
            vec3(1.85, 0.94, 0.40),
            vec3(-0.35, -0.92, 0.),
            4.1,
            0.35,
        );
        // Banker's lamp on the porter's bell desk (aligned directly inside the green shade).
        self.lamp(
            vec3(-6.12, 1.30, 4.11),
            vec3(1.42, 0.76, 0.32),
            vec3(0.24, -0.96, 0.14).normalize(),
            3.2,
            0.30,
        );
        // Railway oil lantern beside Mira's suitcases.
        self.lamp(
            vec3(0.36, 0.24, -4.68),
            vec3(1.45, 0.68, 0.22),
            Vec3::ZERO,
            2.9,
            0.25,
        );
        // Gentle downward graze from the twin brass cowl lamps on the clock's top collar.
        self.lamp(
            vec3(-1.69, 4.46, -6.04),
            vec3(0.42, 0.28, 0.14),
            Vec3::NEG_Y,
            2.2,
            0.28,
        );
        // Warm pools spilling strictly from the 7 LIT Pullman windows & lit vestibule doors
        // (leaving the 3 dark/closed/berth compartments genuinely unlit outside).
        for (z, power) in [
            (-10.30, 0.82),
            (-7.49, 1.00),
            (-6.04, 0.95),
            (-3.16, 1.05),
            (-1.72, 0.98),
            (1.17, 1.08),
            (2.51, 0.92),
        ] {
            self.lamp(
                vec3(2.52, 1.92, z),
                vec3(2.25, 0.96, 0.30) * power,
                vec3(-0.82, -0.57, 0.).normalize(),
                4.6,
                0.52,
            );
        }
        // Photographer's brass studio modeling lamp (placed just in front of the open
        // reflector mouth so raytraced key light hits Ada & camera without blocking anyone).
        self.lamp(
            vec3(-0.59, 1.78, 4.54),
            vec3(2.85, 1.68, 0.82),
            vec3(-0.78, -0.32, -0.54).normalize(),
            5.2,
            0.42,
        );
        self.bulbs.push(LightPoint::new(
            vec3(-0.49, 1.81, 4.60),
            vec3(1.0, 0.62, 0.24),
            0.22,
        ));
        // Victorian cast-iron platform lamp standard in front-right of the bench woman.
        self.lamp(
            vec3(-4.15, 2.28, -1.45),
            vec3(2.85, 1.62, 0.74),
            Vec3::ZERO,
            5.4,
            0.46,
        );
        self.bulbs.push(LightPoint::new(
            vec3(-4.15, 2.28, -1.45),
            vec3(1.0, 0.58, 0.22),
            0.34,
        ));
        // Volumetric raymarched steam rising softly from the dark rail trench strictly
        // beneath the carriage underframe & coping lip (zero smears on the coach flank).
        for (i, z) in [2.15, -0.55, -3.25, -6.15, -9.05].into_iter().enumerate() {
            let center = vec3(2.58, 0.04, z);
            let radii = vec3(0.32, 0.22, 1.15);
            let mut m = Mat4::from_translation(vec3(2.74, -0.14, z));
            m.x_axis = radii.extend(0.);
            let seed_f = 0.19 + 0.17 * i as f32;
            self.room.moving(
                Shape::Plane,
                m,
                Paint([seed_f, 0.35, 0.82, 0.24], [0., 0., 0., 185.]),
                center.extend(-4.0).to_array(),
            );
        }
        // Subtle warm dust motes suspended in the concourse lamp & timetable pools.
        let warm = vec3(1.0, 0.72, 0.38);
        self.dust_pool(vec3(-5.8, 1.55, -0.82), 1.15, 1.25, 28, warm, 101);
        self.dust_pool(vec3(-5.7, 1.45, 4.30), 1.10, 1.15, 24, warm, 211);
        self.dust_pool(vec3(1.6, 1.55, 1.80), 1.35, 1.35, 28, warm, 307);
        self.dust_pool(vec3(1.5, 1.55, -3.20), 1.35, 1.35, 28, warm, 409);
    }

    pub(super) fn dress_glasshouse(&mut self) {
        self.asset("archive_set", self.seed, Mat4::IDENTITY);
        // Grounded contact shadows beneath every archive desk, cabinet, crate, bench & planter.
        for (x, z, w, d, yaw, a) in [
            (0.0, -1.66, 2.05, 1.32, 0., 0.72),
            (0.46, -1.70, 0.62, 0.54, -0.22, 0.72),
            (-0.52, -1.82, 0.48, 0.48, 0., 0.68),
            (3.91, 1.14, 1.52, 0.96, -FRAC_PI_2, 0.70),
            (-4.09, 4.23, 1.52, 0.96, FRAC_PI_2, 0.70),
            (-4.26, -6.35, 1.72, 0.92, FRAC_PI_2, 0.74),
            (2.96, -6.59, 1.56, 0.96, 0., 0.74),
            (1.64, -6.59, 1.56, 0.96, 0., 0.74),
            (-3.96, -2.20, 0.72, 0.72, 0., 0.64),
            (-2.52, 3.92, 1.25, 1.25, 0., 0.56),
            (3.99, 3.91, 1.98, 0.94, -FRAC_PI_2, 0.70),
            (-4.06, 0.79, 1.98, 0.94, FRAC_PI_2, 0.70),
            (-0.85, -7.85, 3.35, 1.48, 0., 0.62),
            (1.06, -5.82, 0.64, 0.64, 0., 0.62),
            (-3.79, -4.55, 1.65, 1.65, 0., 0.64),
            (3.86, -2.75, 1.65, 1.65, 0., 0.64),
            (3.81, 6.79, 1.65, 1.65, 0., 0.64),
            (-3.76, 6.69, 1.65, 1.65, 0., 0.64),
        ] {
            self.contact_shadow(vec3(x, 0., z), w, d, yaw, a);
        }
        // Every archive lamp originates strictly from a visible glowing fixture.
        // Green-shaded brass banker's lamp on the enlarger table.
        self.lamp(
            vec3(-0.60, 1.34, -1.94),
            vec3(1.42, 0.74, 0.30),
            vec3(0.45, -0.88, 0.22).normalize(),
            3.5,
            0.32,
        );
        // Subtle ruby optical beam directly under the enlarger lens onto the glass negative.
        self.lamp(
            vec3(0.0, 1.24, -1.62),
            vec3(1.05, 0.14, 0.05),
            Vec3::NEG_Y,
            1.45,
            0.18,
        );
        // Warm brass task lamps clamped to both prints desks.
        self.lamp(
            vec3(3.75, 1.28, 1.55),
            vec3(1.28, 0.66, 0.26),
            vec3(0.18, -0.94, -0.28).normalize(),
            3.3,
            0.32,
        );
        self.lamp(
            vec3(-3.92, 1.28, 3.78),
            vec3(1.22, 0.64, 0.26),
            vec3(-0.18, -0.94, 0.28).normalize(),
            3.3,
            0.32,
        );
        // Banker's lamp on top of the archive cabinets illuminating the open drawers.
        self.lamp(
            vec3(2.30, 1.99, -6.27),
            vec3(2.05, 1.02, 0.40),
            vec3(0., -0.78, 0.62).normalize(),
            3.9,
            0.35,
        );
        // Standing brass conservatory floor lamp beside the archive cabinet lighting the
        // man at the water curtain and casting warm sidelight into the falling mist.
        self.lamp(
            vec3(1.06, 1.56, -5.82),
            vec3(2.75, 1.52, 0.68),
            Vec3::ZERO,
            5.0,
            0.44,
        );
        self.bulbs.push(LightPoint::new(
            vec3(1.06, 1.58, -5.82),
            vec3(1.0, 0.62, 0.24),
            0.30,
        ));
        // Clamped brass gooseneck work lamp mounted to the west darkroom wash bench
        // (positioned below the enamel shade rim so light reaches trays and Ada at sink).
        self.lamp(
            vec3(-4.24, 1.34, -6.41),
            vec3(1.85, 0.98, 0.42),
            vec3(0.45, -0.82, 0.35).normalize(),
            4.1,
            0.34,
        );
        // Bronze cornice weir light rail & twin submerged basin uplights on the water curtain.
        self.lamp(
            vec3(-0.85, 2.60, -7.72),
            vec3(0.68, 0.80, 0.94),
            Vec3::NEG_Y,
            3.8,
            0.40,
        );
        for sx in [-1.45, -0.25] {
            self.lamp(
                vec3(sx, 0.28, -7.42),
                vec3(0.32, 0.46, 0.56),
                vec3(0., 0.92, -0.39).normalize(),
                2.6,
                0.35,
            );
        }
        // Subtle warm pools from the glowing wall sconces illuminating the hanging drying lines.
        for (x, z) in [(4.72, -2.0), (4.72, 2.0), (-4.72, 2.0)] {
            self.lamp(
                vec3(x, 2.15, z),
                vec3(0.75, 0.44, 0.18),
                vec3(-x.signum() * 0.55, -0.83, 0.).normalize(),
                3.6,
                0.42,
            );
        }
        // Drifting golden dust motes suspended in the warm lamplight pools.
        let warm = vec3(1.0, 0.74, 0.40);
        let cool = vec3(0.62, 0.80, 1.0);
        self.dust_pool(vec3(0.0, 1.45, -1.66), 1.45, 1.40, 56, warm, 503);
        self.dust_pool(vec3(3.75, 1.48, 1.14), 1.25, 1.35, 42, warm, 617);
        self.dust_pool(vec3(-3.95, 1.48, 4.10), 1.25, 1.35, 38, warm, 727);
        self.dust_pool(vec3(2.30, 1.65, -6.10), 1.35, 1.45, 42, warm, 839);
        self.dust_pool(vec3(-0.85, 1.40, -7.20), 1.65, 1.65, 36, cool, 947);
        self.dust_pool(vec3(0.0, 1.75, 2.40), 2.35, 1.60, 36, warm, 1061);
    }
}
