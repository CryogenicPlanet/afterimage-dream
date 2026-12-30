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
}
