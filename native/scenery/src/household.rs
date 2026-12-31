//! What a hotel leaves lying about. Each room is one asset in hotel
//! coordinates, so a hundred small things cost a single draw. Only heavy
//! pieces are solid.
use crate::{model::*, tabletop::drink};

const IRON: Finish = surface("steel", 0x4b4846, 42, 68);
const TOOL_STEEL: Finish = surface("steel", 0x7c848a, 51, 74);
const COPPER: Finish = surface("aged bronze", 0xb9653c, 27, 82);
const TIN: Finish = surface("steel", 0xb9bbb6, 41, 78);
const OAK: Finish = surface("oak", 0x7d5636, 57, 0);
const DARK_OAK: Finish = surface("oak", 0x3f2719, 46, 0);
const CLOTH: Finish = surface("linen", 0xe6ddcb, 84, 0);
const STRIPE: Finish = surface("linen", 0x56779a, 84, 0);
const PAPER: Finish = surface("paper", 0xe9dfc6, 80, 0);
const PRINT: Finish = surface("paper", 0x3a322c, 80, 0);
const RUBBER: Finish = surface("tyre", 0x18181a, 86, 0);
const SLATE: Finish = surface("paper", 0x202623, 77, 0);
const CHINA: Finish = surface("porcelain", 0xf3ece0, 19, 2);
const HIDE: Finish = surface("leather", 0x5b2f22, 45, 2);
const PATENT: Finish = surface("leather", 0x17120f, 21, 4);
const RED: Finish = surface("enamel", 0x9c2620, 34, 5);
const CREAM: Finish = surface("enamel", 0xd8cfb4, 31, 3);
const CORD: Finish = surface("linen", 0x7a6238, 79, 0);
const WINE_GLASS: Finish = surface("porcelain", 0x17301f, 9, 6);
const SMOKE: Finish = surface("crystal", 0xbfcac6, 6, 0);
const WOOL: Finish = surface("velvet", 0x27303f, 90, 0);
const CAMEL: Finish = surface("velvet", 0xa8835a, 90, 0);
const SATIN: Finish = surface("silk", 0xb58f9c, 37, 3);

fn glass(m: &mut Model, at: V, wine: bool) {
    m.apply(at, Quat::IDENTITY, |m| drink(m, wine));
}

/// Build one of these by name. False when the kind belongs to another file.
pub(crate) fn dress(m: &mut Model, kind: &str, seed: u32) -> bool {
    match kind {
        "picture" => picture(m, seed),
        "soiree" => soiree(m),
        "galley" => galley(m),
        "dresser" => dresser(m, seed == 1),
        "motor court" => motor_court(m),
        "landing" => landing(m),
        "litter" => litter(m),
        "pendant" => pendant(m),
        "plate rack" => plate_rack(m, seed),
        "obelisk" => obelisk(m),
        "throne" => throne(m),
        _ => return false,
    }
    true
}

/// A collider around a box in the current frame.
fn solid(m: &mut Model, c: V, s: V) {
    let [x, y, z] = [V::X, V::Y, V::Z].map(|a| (m.angle * a).abs());
    m.solid(m.origin + m.angle * c, x * s.x + y * s.y + z * s.z);
}
fn yaw(a: f32) -> Quat {
    Quat::from_rotation_y(a)
}
fn sheet(m: &mut Model, f: Finish, c: V, size: V, turn: f32) {
    m.apply(c, yaw(turn), |m| m.block(f, V::ZERO, size, 0.0004));
}
/// A page with a few lines of writing and one lifted corner.
fn page(m: &mut Model, c: V, w: f32, d: f32, turn: f32, lines: usize) {
    m.apply(c, yaw(turn), |m| {
        m.grid(PAPER, 5, 5, false, |u, t| {
            let lift = (u + 1. - t - 1.35).max(0.);
            v((u - 0.5) * w, 0.001 + 0.05 * lift * lift, (0.5 - t) * d)
        });
        for i in 0..lines {
            let long = w * (0.74 - 0.19 * ((i * 7) % 3) as f32);
            let z = d * (0.86 * (i as f32 + 0.5) / lines as f32 - 0.43);
            m.block(
                PRINT,
                v((long - w * 0.74) * 0.5, 0.0024, z),
                v(long, 0.0004, d * 0.012),
                0.,
            );
        }
    });
}
/// Claret, burgundy, champagne, hock or something from a decanter, with its
/// label towards +x.
fn bottle(m: &mut Model, c: V, seed: u32) {
    let green = WINE_GLASS;
    let (glass, body, foot, neck, tall): (Finish, f32, f32, f32, f32) = match seed % 5 {
        0 => (green, 0.038, 0.175, 0.228, 0.300),
        1 => (
            surface("porcelain", 0x2c3315, 10, 6),
            0.042,
            0.135,
            0.232,
            0.296,
        ),
        2 => (
            surface("porcelain", 0x14231a, 9, 6),
            0.045,
            0.160,
            0.250,
            0.315,
        ),
        3 => (
            surface("porcelain", 0x4a2710, 9, 6),
            0.036,
            0.130,
            0.275,
            0.345,
        ),
        _ => (SMOKE.alpha(46), 0.044, 0.150, 0.178, 0.245),
    };
    let level = 0.35 + 0.1 * (seed % 7) as f32;
    m.grid(glass, 18, 15, true, |u, t| {
        // A punted base, straight sides, shoulders, a neck and its lip.
        let (r, y) = match (t * 15.).round() as usize {
            0 => (0., 0.012),
            1 => (body * 0.86, 0.),
            2 => (body, 0.006),
            k @ 3..=9 => {
                let k = (k - 3) as f32 / 6.;
                let ease = k * k * (3. - 2. * k);
                (mix(body, 0.0145, ease), mix(foot, neck, k))
            }
            10 => (0.0142, tall - 0.014),
            11 => (0.0175, tall - 0.012),
            12 => (0.0175, tall - 0.002),
            13 => (0.014, tall),
            _ => (0., tall),
        };
        c + radial(u * TAU) * r + V::Y * y
    });
    if seed % 5 == 4 {
        // Spirits show how much of the evening has gone.
        let r = body - 0.004;
        let drink = [0x7a3a0c, 0x9c5a16, 0x3d120a][seed as usize % 3];
        let top = foot * level;
        m.turn(
            surface("porcelain", drink, 12, 2),
            c,
            16,
            &[(0., 0.012), (r, 0.012), (r, top), (0., top)],
        );
    }
    let face = HALF_PI + 0.30 * ((seed * 5 % 7) as f32 - 3.);
    let label = [
        CREAM,
        PAPER,
        surface("paper", 0xc9b27c, 82, 0),
        surface("paper", 0x7b1f22, 70, 0),
        surface("paper", 0xd9d4c4, 74, 0),
    ][(seed / 5 % 5) as usize];
    let (low, high) = [(0.045, 0.118), (0.032, 0.090), (0.052, 0.130)][(seed / 3 % 3) as usize];
    let paper = |m: &mut Model, f: Finish, wide: f32, low: f32, high: f32, off: f32| {
        m.grid(f, 9, 1, false, |u, t| {
            c + radial(face + (u - 0.5) * wide) * (body + off) + V::Y * mix(low, high, t)
        });
    };
    paper(m, label, 2.3, low, high, 0.0006);
    for (wide, y, thick) in [(1.5, 0.72, 0.010), (1.1, 0.48, 0.004), (1.3, 0.30, 0.004)] {
        let y = mix(low, high, y);
        paper(m, PRINT, wide, y, y + thick, 0.0011);
    }
    if seed % 5 < 4 && !seed.is_multiple_of(4) {
        let foil = [GOLD, RED, IRON][(seed / 2 % 3) as usize];
        let from = if seed % 5 == 2 {
            neck - 0.03
        } else {
            neck + 0.02
        };
        m.turn(
            foil,
            c,
            14,
            &[
                (if seed % 5 == 2 { 0.021 } else { 0.0152 }, from),
                (0.0182, tall - 0.012),
                (0.0182, tall + 0.002),
                (0., tall + 0.004),
            ],
        );
    }
}
/// Hang a pan by the hole in its handle.
fn pan(m: &mut Model, hook: V, r: f32, deep: f32, turn: f32) {
    m.apply(hook, yaw(turn), |m| {
        // S-hook seats squarely over the iron rail 4 cm above `hook`.
        m.arc(
            IRON,
            [
                v(0., 0.046, -0.016),
                v(0., 0.064, 0.0),
                v(0., 0.046, 0.016),
                v(0., -0.012, 0.0),
            ],
            0.004,
            0.003,
            8,
        );
        m.block(IRON, v(0., -0.11, 0.), v(0.024, 0.21, 0.007), 0.003);
        m.apply(
            v(0., -0.21 - r, 0.012),
            Quat::from_rotation_x(HALF_PI),
            |m| {
                m.turn(
                    COPPER,
                    V::ZERO,
                    26,
                    &[
                        (0., -deep),
                        (r * 0.95, -deep),
                        (r, -deep * 0.9),
                        (r, 0.),
                        (r + 0.004, 0.003),
                        (r - 0.004, 0.003),
                    ],
                );
                m.turn(
                    TIN,
                    V::ZERO,
                    26,
                    &[
                        (r - 0.004, 0.003),
                        (r - 0.005, -deep * 0.86),
                        (0., -deep * 0.95),
                    ],
                );
            },
        );
    });
}
fn stockpot(m: &mut Model, c: V, r: f32, h: f32, lid: bool) {
    m.turn(
        COPPER,
        c,
        28,
        &[
            (0., 0.),
            (r * 0.97, 0.),
            (r, 0.012),
            (r, h),
            (r + 0.006, h + 0.004),
            (r - 0.005, h + 0.004),
            (r - 0.006, h * 0.6),
            (0., h * 0.6),
        ],
    );
    for s in [-1., 1.] {
        let a = c + v(s * r, h * 0.76, 0.);
        m.arc(
            BRONZE,
            [
                a - V::Z * 0.045,
                a + v(s * 0.05, 0.01, -0.045),
                a + v(s * 0.05, 0.01, 0.045),
                a + V::Z * 0.045,
            ],
            0.007,
            0.007,
            9,
        );
    }
    if lid {
        m.apply(
            c + v(0.02, h + 0.012, 0.),
            Quat::from_rotation_z(0.07),
            |m| {
                m.turn(
                    COPPER,
                    V::ZERO,
                    26,
                    &[(r + 0.004, 0.), (r, 0.008), (r * 0.5, 0.022), (0., 0.026)],
                );
                m.arc(
                    BRONZE,
                    [
                        v(-0.05, 0.02, 0.),
                        v(-0.04, 0.07, 0.),
                        v(0.04, 0.07, 0.),
                        v(0.05, 0.02, 0.),
                    ],
                    0.006,
                    0.006,
                    8,
                );
            },
        );
    }
}
/// Folded cloths, never squarely stacked.
fn linens(m: &mut Model, c: V, w: f32, d: f32, count: usize, seed: u32) {
    let mut rng = Random::new(seed);
    for i in 0..count {
        let f = if i % 4 == 2 { STRIPE } else { CLOTH };
        let at = c + v(rng.span(-0.008, 0.008), 0.014 + i as f32 * 0.024, 0.);
        m.apply(at, yaw(rng.span(-0.07, 0.07)), |m| {
            m.block(f, V::ZERO, v(w, 0.023, d), 0.010)
        });
    }
}
/// A coat on a hanger. The cloth falls from the shoulders in deep folds.
fn coat(m: &mut Model, f: Finish, hook: V, turn: f32, long: f32) {
    m.apply(hook, yaw(turn), |m| {
        m.arc(
            IRON,
            [
                V::ZERO,
                v(0.03, 0.02, 0.),
                v(0.03, -0.06, 0.),
                v(0., -0.07, 0.),
            ],
            0.003,
            0.003,
            8,
        );
        m.grid(f, 40, 16, true, |u, t| {
            let (s, c) = (u * TAU).sin_cos();
            let drop = t.powf(1.25);
            let fold = 1.
                + 0.10 * drop * (7. * u * TAU + 3. * t).sin()
                + 0.05 * (13. * u * TAU).cos() * drop;
            let shoulder = (t / 0.10).min(1.).sqrt();
            v(
                s * (0.045 + 0.185 * shoulder + 0.03 * drop) * fold,
                -0.075 - 0.10 * (1. - (1. - s * s).max(0.).sqrt()) * shoulder - long * drop,
                c * (0.035 + 0.045 * shoulder + 0.045 * drop) * fold,
            )
        });
        for s in [-1., 1.] {
            m.tube(f, 11, 12, |t| {
                let bend = v(0.035 * s * (t * PI).sin(), 0., 0.05 * t);
                (
                    v(0.205 * s, -0.16 - 0.56 * t, 0.) + bend,
                    0.062 - 0.012 * t + 0.004 * (t * 21.).sin(),
                )
            });
        }
        m.block(BRONZE, v(0.02, -0.34, 0.115), v(0.014, 0.014, 0.006), 0.003);
    });
}
fn shoe(m: &mut Model, f: Finish, c: V, turn: f32, heel: f32) {
    m.apply(c, yaw(turn), |m| {
        // Sole and upper follow one last. A dress shoe opens at the ankle.
        let lift = |t: f32| heel * (1. - (t / 0.62).min(1.)).powf(1.4);
        let wide =
            |t: f32| 0.032 + 0.013 * (t * PI * 1.15 - 0.55).sin() - 0.02 * (t - 0.86).max(0.) * 5.;
        m.grid(f, 14, 14, false, |u, t| {
            let a = (u - 0.5) * PI;
            let tall = 0.062 - 0.040 * (t / 0.45).min(1.);
            let open = if t < 0.42 { 0.45 } else { 1. };
            v(
                a.sin() * wide(t),
                lift(t) + 0.004 + tall * (a.cos() * open).max(0.).powf(0.6),
                -0.13 + 0.26 * t,
            )
        });
        m.grid(PATENT, 6, 14, false, |u, t| {
            v(
                (0.5 - u) * 2.06 * wide(t),
                lift(t) + 0.002,
                -0.13 + 0.262 * t,
            )
        });
        m.rod(
            PATENT,
            v(0., 0., -0.108),
            v(0., heel + 0.004, -0.112),
            if heel > 0.04 { 0.006 } else { 0.028 },
            0.026,
            10,
        );
    });
}
fn tag(m: &mut Model, a: V, turn: f32) {
    m.apply(a, yaw(turn), |m| {
        m.rod(CORD, V::ZERO, v(0.01, -0.045, 0.004), 0.0012, 0.0012, 5);
        m.block(
            PAPER,
            v(0.012, -0.085, 0.005),
            v(0.045, 0.08, 0.0012),
            0.0004,
        );
        m.ring(BRONZE, v(0.011, -0.05, 0.005), 0.003, 0.001, 8);
    });
}

/// A stretch of wall people have pinned things to for years, facing +Z. What
/// was torn down has left its corners and its tape behind.
fn notices(m: &mut Model, wide: f32, tall: f32, seed: u32) {
    let mut rng = Random::new(seed);
    let tape = surface("paper", 0xb79c62, 52, 0);
    let tints = [
        PAPER,
        CREAM,
        surface("paper", 0xc9b27c, 82, 0),
        surface("paper", 0xa9bab4, 82, 0),
    ];
    let count = (wide * tall * 17.) as usize;
    for i in 0..count {
        let (w, h) = (rng.span(0.09, 0.21), rng.span(0.12, 0.29));
        let c = v(
            rng.span(-0.5, 0.5) * (wide - w),
            rng.span(-0.5, 0.5) * (tall - h),
            0.0015 + 0.0011 * i as f32,
        );
        let turn = Quat::from_rotation_z(rng.span(-0.10, 0.10));
        let gone = i % 3 == 0;
        m.apply(c, turn, |m| {
            if !gone {
                // Held at the top, so the foot has curled off the wall.
                let curl = rng.span(0.004, 0.030);
                m.grid(tints[i % 4], 4, 6, false, |u, t| {
                    let low = 1. - t;
                    v((u - 0.5) * w, (t - 0.5) * h, curl * low * low * low)
                });
                for k in 0..(h / 0.022) as usize {
                    let long = w * rng.span(0.35, 0.80);
                    let y = h * 0.40 - 0.020 * k as f32;
                    let low = 0.5 - y / h;
                    let at = v((long - w * 0.82) * 0.5, y, curl * low * low * low + 0.0008);
                    let bold = if k == 0 { 0.009 } else { 0.0035 };
                    m.block(PRINT, at, v(long, bold, 0.0004), 0.);
                }
            }
            for s in [-1., 1.] {
                let at = v(0.46 * w * s, 0.47 * h, 0.0012);
                m.apply(
                    at,
                    Quat::from_rotation_z(0.75 * s + rng.span(-0.2, 0.2)),
                    |m| m.block(tape, V::ZERO, v(0.046, 0.017, 0.0005), 0.),
                );
                if gone {
                    let scrap = v(rng.span(0.02, 0.05), rng.span(0.02, 0.05), 0.0006);
                    m.block(tints[i % 4], at - v(0.016 * s, 0.018, 0.0004), scrap, 0.);
                }
            }
        });
    }
}
/// Where the garage's end wall is thickened to carry the beams.
pub const PIERS: [f32; 8] = [-21.68, -15.48, -9.29, -3.1, 3.1, 9.29, 15.48, 21.68];
/// A station clock, face towards +Z.
fn dial(m: &mut Model, r: f32) {
    m.apply(V::Z * 0.05, Quat::from_rotation_x(HALF_PI), |m| {
        m.disc(CREAM, V::ZERO, r, 0.06, 44);
        m.ring(IRON, V::Y * 0.032, r, 0.022, 44);
    });
    for i in 0..60 {
        let a = i as f32 * TAU / 60.;
        let long = if i % 5 == 0 { 0.16 } else { 0.05 };
        let d = v(a.sin(), a.cos(), 0.);
        m.apply(
            d * r * (0.86 - long * 0.5) + V::Z * 0.0805,
            Quat::from_rotation_z(-a),
            |m| {
                m.block(
                    PRINT,
                    V::ZERO,
                    v(r * if i % 5 == 0 { 0.045 } else { 0.014 }, r * long, 0.002),
                    0.,
                )
            },
        );
    }
    // Twenty to twelve. It has said so for years.
    for (a, long, wide) in [(-0.17_f32, 0.52, 0.06), (-2.094, 0.78, 0.04)] {
        let d = v(a.sin(), a.cos(), 0.);
        m.apply(
            d * r * long * 0.42 + V::Z * 0.086,
            Quat::from_rotation_z(-a),
            |m| m.block(PRINT, V::ZERO, v(r * wide, r * long, 0.003), 0.001),
        );
    }
    m.oval(BRONZE, V::Z * 0.088, V::splat(r * 0.05), 10);
}
/// Food in one colour. Wax lets a little light through, as pastry does.
const fn food(c: u32, rough: u8) -> Finish {
    surface("wax", c, rough, 0)
}
fn salver(m: &mut Model, w: f32, d: f32) {
    m.grid(STEEL, 40, 8, true, |u, t| {
        const RIM: [(f32, f32); 9] = [
            (0., 0.010),
            (0.70, 0.010),
            (0.78, 0.013),
            (0.93, 0.026),
            (0.975, 0.028),
            (1., 0.024),
            (0.97, 0.019),
            (0.72, 0.),
            (0.0, 0.),
        ];
        let (r, y) = RIM[8 - (t * 8.).round() as usize];
        let edge = 1. + 0.018 * (u * TAU * 10.).cos() * r.powi(6);
        radial(u * TAU) * v(w * 0.5 * r * edge, 0., d * 0.5 * r * edge) + V::Y * y
    });
}
/// One dish of a cold supper, already picked at. The base is on the slab.
fn dish(m: &mut Model, kind: usize, rng: &mut Random) {
    let herb = food(0x4d6a2c, 71);
    let crumb = food(0xc48a4a, 74);
    match kind {
        // Under a silver cover.
        0 => {
            salver(m, 0.56, 0.42);
            m.apply(V::Y * 0.022, Quat::IDENTITY, |m| {
                let dome: [(f32, f32); 9] = [
                    (0.99, 0.),
                    (1., 0.012),
                    (0.96, 0.018),
                    (0.95, 0.06),
                    (0.90, 0.115),
                    (0.74, 0.172),
                    (0.45, 0.205),
                    (0.14, 0.215),
                    (0., 0.216),
                ];
                m.grid(STEEL, 40, 8, true, |u, t| {
                    let (r, y) = dome[(t * 8.).round() as usize];
                    let flute = 1. + 0.010 * (u * TAU * 20.).cos() * (t * PI).sin();
                    radial(u * TAU) * v(0.225 * r, 0., 0.165 * r) * flute + V::Y * y
                });
                m.arc(
                    STEEL,
                    [
                        v(-0.045, 0.21, 0.),
                        v(-0.055, 0.275, 0.),
                        v(0.055, 0.275, 0.),
                        v(0.045, 0.21, 0.),
                    ],
                    0.009,
                    0.009,
                    14,
                );
            });
        }
        // A ham with the first slices off.
        1 => {
            salver(m, 0.60, 0.40);
            m.grid(food(0x9a4a22, 38), 32, 18, true, |u, t| {
                let a = PI * (t - 0.5);
                let score = 0.004 * ((u * 38.).sin() * (t * 25. + u * 12.).sin()).abs();
                let p = (radial(u * TAU) * a.cos() + V::Y * a.sin()) * (1. - score * 6.);
                let taper = 1. - 0.42 * p.x.max(0.);
                let cut = (p.x * 0.17).max(-0.115);
                v(cut - 0.03, 0.098 + p.y * 0.082 * taper, p.z * 0.105 * taper)
            });
            m.apply(v(-0.146, 0.098, 0.), Quat::from_rotation_z(HALF_PI), |m| {
                m.disc(food(0xc97565, 52), V::ZERO, 0.056, 0.003, 22);
                m.disc(IVORY, V::Y * 0.002, 0.012, 0.003, 12);
            });
            m.rod(
                IVORY,
                v(0.12, 0.10, 0.),
                v(0.25, 0.115, 0.),
                0.016,
                0.013,
                10,
            );
            for i in 0..4 {
                let c = v(
                    -0.19 - 0.012 * i as f32,
                    0.03 + 0.006 * i as f32,
                    0.02 * i as f32,
                );
                m.apply(c, Quat::from_rotation_z(0.35 + 0.1 * i as f32), |m| {
                    m.disc(food(0xcf7f6c, 50), V::ZERO, 0.055, 0.004, 18)
                });
            }
            for i in 0..16 {
                let a = i as f32 * 2.4;
                let p = radial(a) * v(0.20, 0., 0.145) + V::Y * 0.032;
                let f = if i % 3 == 0 { herb } else { food(0xd0983f, 52) };
                m.oval(f, p, v(0.022, 0.016, 0.019) * rng.span(0.7, 1.15), 9);
            }
        }
        // Three tiers of small cakes, the best ones gone.
        2 => {
            // Turned pedestal foot grounds the bottom porcelain tier on the counter.
            m.turn(
                GOLD,
                V::ZERO,
                24,
                &[
                    (0., 0.),
                    (0.072, 0.),
                    (0.070, 0.008),
                    (0.044, 0.016),
                    (0.018, 0.026),
                    (0.012, 0.036),
                ],
            );
            m.rod(GOLD, V::ZERO, V::Y * 0.52, 0.006, 0.006, 10);
            m.ring(GOLD, V::Y * 0.545, 0.024, 0.004, 18);
            for (i, (r, y)) in [(0.175, 0.035), (0.135, 0.20), (0.095, 0.35)]
                .into_iter()
                .enumerate()
            {
                m.turn(
                    CHINA,
                    V::Y * y,
                    34,
                    &[
                        (0., -0.004),
                        (r * 0.6, -0.004),
                        (r, 0.012),
                        (r + 0.004, 0.015),
                        (r * 0.98, 0.015),
                        (r * 0.62, 0.002),
                        (0., 0.002),
                    ],
                );
                let count = 13 - 3 * i;
                for k in 0..count {
                    if rng.unit() < 0.27 {
                        continue;
                    }
                    let c = radial(k as f32 * TAU / count as f32) * r * 0.76 + V::Y * (y + 0.004);
                    let f = [
                        food(0xd9a0a4, 58),
                        food(0xa9bd84, 58),
                        food(0x5a3220, 44),
                        food(0xe2c27c, 58),
                    ][(k + i) % 4];
                    m.disc(f, c + V::Y * 0.007, 0.019, 0.011, 14);
                    m.disc(IVORY, c + V::Y * 0.0145, 0.017, 0.005, 12);
                    m.disc(f, c + V::Y * 0.022, 0.019, 0.011, 14);
                }
            }
        }
        // A salmon in aspic under lemon.
        3 => {
            salver(m, 0.72, 0.30);
            let body = |t: f32| 0.052 * (t * PI).sin().max(0.).powf(0.55) * (1. - 0.45 * t);
            m.grid(food(0xc98a78, 26), 18, 30, true, |u, t| {
                let (s, c) = (u * TAU).sin_cos();
                let r = body(t) + 0.004;
                let bend = 0.018 * (t * 5.).sin();
                v(-0.27 + 0.50 * t, 0.022 + (r + r * c) * 0.72, bend + s * r)
            });
            m.grid(food(0x6f7477, 30), 6, 1, false, |u, t| {
                v(0.21 + 0.075 * t, 0.045, (u - 0.5) * (0.03 + 0.12 * t))
            });
            for i in 0..9 {
                let t = 0.16 + i as f32 * 0.085;
                let c = v(
                    -0.27 + 0.5 * t,
                    0.026 + 1.45 * body(t),
                    0.018 * (t * 5.).sin(),
                );
                m.apply(c, Quat::from_rotation_z(-0.32), |m| {
                    m.disc(food(0xe3c043, 40), V::ZERO, 0.022, 0.003, 14);
                });
            }
            for i in 0..22 {
                let a = i as f32 * 2.4;
                let p = radial(a) * v(0.29, 0., 0.112) + V::Y * 0.03;
                m.oval(herb, p, v(0.020, 0.008, 0.012) * rng.span(0.6, 1.3), 7);
            }
        }
        // Cheeses with a wedge taken.
        4 => {
            m.block(OAK, V::Y * 0.013, v(0.50, 0.026, 0.32), 0.008);
            for (x, z, r, h, f) in [
                (-0.13, 0.02, 0.085, 0.055, food(0xe8dcc0, 77)),
                (0.05, -0.06, 0.055, 0.045, food(0xd5a045, 55)),
                (0.16, 0.05, 0.045, 0.035, food(0xe6e0cf, 70)),
            ] {
                let slice = 0.82;
                m.grid(f, 26, 4, false, |u, t| {
                    let (r, y) = [(0., 0.), (r, 0.), (r * 1.01, h * 0.5), (r, h), (0., h)]
                        [(t * 4.).round() as usize];
                    v(x, 0.026 + y, z) + radial(u * TAU * slice) * r
                });
                for a in [0., TAU * slice] {
                    let s = if a == 0. { -1. } else { 1. };
                    m.grid(food(0xecd9a0, 60), 1, 1, false, |u, t| {
                        let k = if s < 0. { u } else { 1. - u };
                        v(x, 0.026 + h * t, z) + radial(a) * r * k
                    });
                }
            }
            for i in 0..26 {
                let p = v(0.03, 0.036, 0.095)
                    + radial(i as f32 * 2.4) * 0.011 * (i as f32).sqrt()
                    + V::Y * rng.span(0., 0.02);
                m.oval(food(0x3b1a33, 34), p, V::splat(0.0095), 8);
            }
        }
        // Rows of canapes. People take from the near side.
        5 => {
            m.block(STEEL, V::Y * 0.006, v(0.62, 0.012, 0.36), 0.005);
            for i in 0..32 {
                let (x, z) = ((i % 8) as f32, (i / 8) as f32);
                if rng.unit() < 0.12 + 0.17 * z {
                    // Only a few vacated spots leave irregular crumbs, never a polka-dot grid.
                    if rng.unit() < 0.35 {
                        for _ in 0..2 {
                            m.oval(
                                crumb,
                                v(
                                    0.075 * (x - 3.5) + rng.span(-0.018, 0.018),
                                    0.013,
                                    0.08 * (z - 1.5) + rng.span(-0.018, 0.018),
                                ),
                                V::splat(rng.span(0.0022, 0.0042)),
                                5,
                            );
                        }
                    }
                    continue;
                }
                let jog = v(rng.span(-0.007, 0.007), 0., rng.span(-0.007, 0.007));
                m.apply(
                    v(0.075 * (x - 3.5), 0.012, 0.08 * (z - 1.5)) + jog,
                    yaw(rng.span(-0.4, 0.4)),
                    |m| {
                        m.block(crumb, V::Y * 0.008, v(0.042, 0.016, 0.042), 0.004);
                        let top =
                            [food(0xd86a42, 42), food(0xeee3c4, 60), food(0x1d1a1c, 28)][i % 3];
                        m.oval(top, V::Y * 0.020, v(0.017, 0.008, 0.016), 9);
                        m.oval(herb, v(0.006, 0.028, 0.), v(0.008, 0.003, 0.005), 6);
                    },
                );
            }
        }
        // A tower of choux that has lost its corner.
        6 => {
            m.turn(
                CHINA,
                V::ZERO,
                32,
                &[
                    (0.07, 0.),
                    (0.03, 0.05),
                    (0.05, 0.065),
                    (0.17, 0.072),
                    (0.17, 0.08),
                    (0., 0.08),
                ],
            );
            // Solid caramel-glazed core keeps adjacent choux nestled without gaps or floating balls.
            let glaze = food(0xa86424, 24);
            m.turn(
                glaze,
                V::Y * 0.08,
                22,
                &[(0.112, 0.), (0.082, 0.09), (0.044, 0.19), (0.012, 0.27), (0., 0.285)],
            );
            // Stacked touching rings of choux resting solidly on the y=0.08 stand.
            let rings: &[(f32, f32, usize)] = &[
                (0.097, 0.116, 15),
                (0.130, 0.103, 13),
                (0.163, 0.089, 12),
                (0.196, 0.075, 10),
                (0.229, 0.061, 8),
                (0.262, 0.047, 7),
                (0.295, 0.033, 5),
                (0.328, 0.019, 3),
                (0.358, 0.000, 1),
            ];
            for (tier, &(y, rad, count)) in rings.iter().enumerate() {
                let phase = tier as f32 * 0.45;
                for k in 0..count {
                    let a = phase + k as f32 * TAU / count as f32;
                    if (5..=7).contains(&tier) && (a % TAU) < 1.15 {
                        continue;
                    }
                    let puff = food([0xc58a3e, 0xbc7e34, 0xce9447][(tier + k) % 3], 38);
                    let jitter = v(rng.span(-0.003, 0.003), rng.span(-0.002, 0.002), rng.span(-0.003, 0.003));
                    m.oval(puff, radial(a) * rad + V::Y * y + jitter, v(0.025, 0.021, 0.025), 12);
                }
            }
            m.tube(food(0xe2ab55, 20), 5, 84, |t| {
                (
                    radial(t * 39.) * (0.140 * (1. - t) + 0.022) + V::Y * (0.092 + 0.275 * t),
                    0.0012,
                )
            });
        }
        // Oysters on ice.
        _ => {
            m.turn(
                STEEL,
                V::ZERO,
                36,
                &[
                    (0.09, 0.),
                    (0.05, 0.05),
                    (0.06, 0.07),
                    (0.23, 0.10),
                    (0.235, 0.105),
                    (0.21, 0.10),
                    (0., 0.09),
                ],
            );
            for i in 0..60 {
                let p = radial(i as f32 * 2.4) * 0.026 * (i as f32).sqrt() + V::Y * 0.104;
                m.apply(p, yaw(i as f32 * 1.7), |m| {
                    m.block(GLASS, V::ZERO, V::splat(rng.span(0.014, 0.028)), 0.004)
                });
            }
            for i in 0..11 {
                let a = i as f32 * TAU / 11.;
                m.apply(radial(a) * 0.145 + V::Y * 0.122, yaw(a), |m| {
                    m.grid(food(0x8d8677, 66), 14, 4, true, |u, t| {
                        let edge = 1. + 0.09 * (u * TAU * 5.).sin();
                        radial(u * TAU) * v(0.030, 0., 0.042) * t * edge + V::Y * 0.015 * t * t
                    });
                    if i % 4 != 1 {
                        m.oval(food(0xcfc8b4, 14), V::Y * 0.007, v(0.018, 0.006, 0.026), 10);
                    }
                });
            }
            m.oval(
                food(0xe3c043, 40),
                v(0., 0.135, 0.),
                v(0.03, 0.024, 0.024),
                12,
            );
        }
    }
}

/// Mitred frame around an opening, in the XY plane and proud along Z.
fn surround(m: &mut Model, f: Finish, w: f32, h: f32, wide: f32, deep: f32) {
    const RIM: [(f32, f32); 13] = [
        (0., 0.08),
        (0., 0.34),
        (0.07, 0.40),
        (0.14, 0.32),
        (0.22, 0.26),
        (0.42, 0.34),
        (0.58, 0.58),
        (0.68, 0.88),
        (0.77, 1.),
        (0.86, 0.94),
        (0.92, 0.72),
        (1., 0.66),
        (1., 0.),
    ];
    for k in 0..4 {
        let (along, across) = if k % 2 == 0 { (w, h) } else { (h, w) };
        let turn = Quat::from_rotation_z(k as f32 * HALF_PI);
        m.apply(V::ZERO, turn, |m| {
            m.grid(f, 1, RIM.len() - 1, false, |u, t| {
                let (o, z) = RIM[(t * (RIM.len() - 1) as f32).round() as usize];
                let half = along * 0.5 + o * wide;
                v((2. * u - 1.) * half, across * 0.5 + o * wide, z * deep)
            });
        });
    }
}
/// A canvas picks its subject by the whole part of u.
fn canvas(m: &mut Model, subject: u32, c: V, w: f32, h: f32) {
    let paint = surface("oil painting", 0xffffff, 41, 0);
    m.mapped(paint, 1, 1, false, |u, t| {
        (
            c + v((u - 0.5) * w, (t - 0.5) * h, 0.),
            [subject as f32 + 0.002 + 0.996 * u, t],
        )
    });
}
/// One thing to hang in a wall panel. The origin is on the silk.
fn picture(m: &mut Model, seed: u32) {
    let hang = |m: &mut Model, y: f32, w: f32, h: f32, tilt: f32, build: &dyn Fn(&mut Model)| {
        let nail = v(0., y + h * 0.5 + 0.20, 0.012);
        m.oval(BRONZE, nail, V::splat(0.009), 9);
        for s in [-1., 1.] {
            let eye = v(s * w * 0.36, y + h * 0.5 + 0.02, 0.012);
            m.rod(CORD, nail, eye, 0.0017, 0.0017, 5);
        }
        let turn = Quat::from_rotation_z(tilt) * Quat::from_rotation_x(0.022);
        m.apply(v(0., y, 0.010), turn, |m| build(m));
    };
    match seed % 8 {
        // Lake, sailing ship and fruit in heavy gilt.
        k @ (0 | 5 | 7) => {
            let (w, h) = [(0.84, 0.56), (0.76, 0.50), (0.52, 0.62)][(k as usize) / 3];
            hang(
                m,
                2.24,
                w,
                h,
                [0.012, -0.017, 0.008][k as usize / 3],
                &|m| {
                    canvas(m, k, V::Z * 0.006, w, h);
                    surround(m, GOLD, w, h, 0.095, 0.052);
                    for (x, y) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
                        let c = v(x * (w * 0.5 + 0.05), y * (h * 0.5 + 0.05), 0.045);
                        for i in 0..5 {
                            let a = (i as f32 - 2.) * 0.44 + (-y).atan2(-x);
                            let d = v(a.cos(), a.sin(), 0.);
                            m.oval(GOLD, c + d * 0.030, v(0.013, 0.013, 0.012), 7);
                        }
                        m.oval(GOLD, c, v(0.017, 0.017, 0.016), 9);
                    }
                    m.block(
                        BRONZE,
                        v(0., -h * 0.5 - 0.047, 0.050),
                        v(0.11, 0.020, 0.004),
                        0.002,
                    );
                },
            );
        }
        // The founder, in black walnut.
        1 => hang(m, 2.26, 0.54, 0.70, -0.010, &|m| {
            canvas(m, 1, V::Z * 0.006, 0.54, 0.70);
            surround(m, GOLD, 0.54, 0.70, 0.030, 0.026);
            surround(m, DARK_OAK, 0.60, 0.76, 0.075, 0.048);
        }),
        // Two flower prints on wide mounts.
        2 => {
            for (y, k, tilt) in [(2.62, 2, 0.014), (1.92, 8, -0.021)] {
                hang(m, y, 0.36, 0.44, tilt, &|m| {
                    m.block(PAPER, V::Z * 0.004, v(0.36, 0.44, 0.004), 0.001);
                    canvas(m, k, V::Z * 0.0075, 0.25, 0.32);
                    surround(m, DARK_OAK, 0.36, 0.44, 0.026, 0.024);
                });
            }
        }
        // An arched glass, foxed at the edges.
        3 => {
            let glass = surface("looking glass", 0xc6cfce, 5, 97);
            let rim = |a: f32, k: f32| {
                let (s, c) = a.sin_cos();
                v(
                    c * 0.37 * k,
                    if s > 0. {
                        0.44 + s * 0.30 * k
                    } else {
                        -0.62 * k
                    },
                    0.,
                )
            };
            m.apply(V::Y * 2.05, Quat::from_rotation_x(0.018), |m| {
                m.grid(glass, 48, 1, true, |u, t| rim(u * TAU, t) + V::Z * 0.014);
                for (k, r, f) in [
                    (1.02, 0.020, GOLD),
                    (1.10, 0.030, GOLD),
                    (1.17, 0.012, BRONZE),
                ] {
                    m.tube(f, 8, 72, |t| (rim(t * TAU, k) + V::Z * 0.018, r));
                }
                for i in 0..7 {
                    let a = (i as f32 - 3.) * 0.30;
                    let d = v(a.sin(), a.cos(), 0.);
                    m.oval(
                        GOLD,
                        v(0., 0.80, 0.03) + d * 0.075,
                        v(0.026, 0.026, 0.018),
                        9,
                    );
                }
                m.oval(GOLD, v(0., 0.79, 0.04), v(0.04, 0.03, 0.026), 12);
            });
        }
        // Staff photographs, hung whenever there was a nail.
        4 => {
            for (x, y, w, h, k, tilt) in [
                (-0.27, 2.62, 0.30, 0.22, 6, 0.02),
                (0.15, 2.66, 0.22, 0.29, 1, -0.012),
                (-0.24, 2.18, 0.24, 0.32, 8, -0.026),
                (0.17, 2.20, 0.34, 0.24, 0, 0.009),
                (-0.05, 1.76, 0.42, 0.19, 5, 0.017),
            ] {
                m.apply(V::X * x, Quat::IDENTITY, |m| {
                    hang(m, y, w, h, tilt, &|m| {
                        m.block(PAPER, V::Z * 0.004, v(w, h, 0.004), 0.001);
                        canvas(m, k + 10, V::Z * 0.0075, w - 0.06, h - 0.06);
                        surround(m, [DARK_OAK, BRONZE][k as usize % 2], w, h, 0.017, 0.018);
                    });
                });
            }
        }
        // The architect's elevation of the hotel.
        _ => hang(m, 2.26, 0.80, 0.52, 0.006, &|m| {
            m.block(PAPER, V::Z * 0.004, v(0.80, 0.52, 0.004), 0.001);
            canvas(m, 6, V::Z * 0.0075, 0.68, 0.40);
            surround(m, HIDE, 0.80, 0.52, 0.034, 0.028);
        }),
    }
}

/// What stands on and over one of the long dressers. The cellar's has wine on
/// its shelves, the pastry cook's has dry stores.
fn dresser(m: &mut Model, wine: bool) {
    let mut rng = Random::new(if wine { 5113 } else { 6203 });
    let mould = |m: &mut Model, c: V, r: f32| {
        m.grid(COPPER, 40, 8, true, |u, t| {
            let flute = 1. + 0.07 * (u * TAU * 10.).cos().abs() * (t * PI).sin();
            let x = r * (1. - 0.62 * t * t) * flute;
            c + radial(u * TAU) * x + V::Y * r * 1.15 * (t * PI * 0.5).sin()
        });
    };
    for bay in 0..6 {
        let mid = bay as f32 - 2.5;
        for (row, y) in [1.9425, 2.5535].into_iter().enumerate() {
            let mut z = mid - 0.43 + rng.span(0., 0.05);
            // Bought by the case, so neighbours usually match.
            let mut case = rng.span(0., 97.) as u32;
            if wine && (bay * 3 + row) % 5 == 1 {
                // Laid down, corks out.
                for (level, count) in [5, 4, 2].into_iter().enumerate() {
                    for k in 0..count {
                        let up = 0.046 + 0.080 * level as f32;
                        let along = mid + 0.092 * (k as f32 - 2. + 0.5 * level as f32);
                        let end = v(-0.375 + rng.span(0., 0.02), y + up, along);
                        m.apply(end, Quat::from_rotation_z(-HALF_PI), |m| {
                            bottle(m, V::ZERO, case + 25 * k)
                        });
                    }
                }
                continue;
            }
            while z < mid + 0.38 {
                let c = v(-0.215 + rng.span(-0.03, 0.03), y, z + 0.05);
                let pick = rng.unit();
                z += if wine {
                    // Mix cellar bottles of varied height with laid-down bottles, carafes and
                    // wine coolers so the shelves never read as identical soldiers in a row.
                    if pick > 0.72 {
                        case = rng.span(0., 97.) as u32;
                    }
                    if pick < 0.16 {
                        0.15
                    } else if pick < 0.28 && z < mid + 0.18 {
                        // A pair of bottles resting horizontally in a timber cradle.
                        m.block(OAK, c + v(0., 0.012, 0.06), v(0.22, 0.020, 0.17), 0.004);
                        for dz in [0.01, 0.11] {
                            m.apply(
                                c + v(-0.12, 0.058, dz),
                                Quat::from_rotation_z(-HALF_PI) * yaw(rng.span(-0.06, 0.06)),
                                |m| bottle(m, V::ZERO, case + (dz * 100.) as u32),
                            );
                        }
                        0.23
                    } else if pick < 0.38 && z < mid + 0.24 {
                        // A glass decanter or squat spirit bottle.
                        let squat = surface("porcelain", 0x3b2414, 12, 6);
                        m.turn(
                            squat,
                            c + V::Z * 0.02,
                            18,
                            &[
                                (0., 0.),
                                (0.056, 0.),
                                (0.062, 0.02),
                                (0.060, 0.11),
                                (0.022, 0.16),
                                (0.018, 0.21),
                                (0.024, 0.22),
                                (0., 0.23),
                            ],
                        );
                        m.block(CREAM, c + v(0.061, 0.07, 0.02), v(0.004, 0.05, 0.06), 0.001);
                        0.16
                    } else if pick < 0.46 && row == 0 && z < mid + 0.22 {
                        // A copper champagne cooler breaking up the bottle line.
                        m.turn(
                            COPPER,
                            c + V::Z * 0.04,
                            22,
                            &[
                                (0., 0.),
                                (0.068, 0.),
                                (0.075, 0.02),
                                (0.095, 0.21),
                                (0.102, 0.22),
                                (0.090, 0.21),
                                (0., 0.04),
                            ],
                        );
                        0.22
                    } else {
                        let scale_h: f32 = if pick > 0.86 { 1.14 } else if pick > 0.68 { 0.88 } else { 1.0 };
                        let r_mul: f32 = if pick > 0.86 { 1.12 } else { 1.0 };
                        if (scale_h - 1.0).abs() < 0.01 {
                            bottle(m, c, case);
                        } else {
                            let label = [CREAM, RED, PAPER][(rng.unit() * 29.) as usize % 3];
                            m.turn(
                                WINE_GLASS,
                                c,
                                16,
                                &[
                                    (0., 0.004),
                                    (0.034 * r_mul, 0.),
                                    (0.038 * r_mul, 0.006),
                                    (0.038 * r_mul, 0.175 * scale_h),
                                    (0.034 * r_mul, 0.198 * scale_h),
                                    (0.017 * r_mul, 0.228 * scale_h),
                                    (0.0145, 0.245 * scale_h),
                                    (0.0145, 0.292 * scale_h),
                                    (0.017, 0.294 * scale_h),
                                    (0.017, 0.305 * scale_h),
                                    (0., 0.305 * scale_h),
                                ],
                            );
                            m.turn(
                                label,
                                c,
                                16,
                                &[
                                    (0.0387 * r_mul, 0.062 * scale_h),
                                    (0.0387 * r_mul, 0.138 * scale_h),
                                ],
                            );
                        }
                        if pick > 0.86 { 0.135 } else { 0.108 }
                    }
                } else if pick < 0.56 {
                    let r = rng.span(0.052, 0.078);
                    let tall = r * rng.span(2.1, 3.3);
                    let glaze = [CREAM, CHINA, surface("porcelain", 0x7d8f86, 24, 3)]
                        [(pick * 40.) as usize % 3];
                    m.turn(
                        glaze,
                        c,
                        22,
                        &[
                            (0., 0.),
                            (r * 0.92, 0.),
                            (r, 0.012),
                            (r, tall - 0.02),
                            (r * 0.90, tall),
                            (r * 0.96, tall + 0.006),
                            (r * 0.94, tall + 0.022),
                            (r * 0.2, tall + 0.034),
                            (r * 0.24, tall + 0.052),
                            (0., tall + 0.060),
                        ],
                    );
                    m.block(
                        PAPER,
                        c + v(r * 0.985, tall * 0.55, 0.),
                        v(0.006, 0.045, r * 0.9),
                        0.001,
                    );
                    2. * r + 0.018
                } else if pick < 0.70 {
                    mould(m, c, 0.082);
                    0.19
                } else if pick < 0.86 {
                    // Recipes, none of them ever written down in full.
                    for k in 0..5 {
                        let tall = 0.21 + 0.025 * ((k * 3 + bay) % 4) as f32;
                        let f = [HIDE, WOOL, RED, DARK_OAK, STRIPE][(k + row + bay) % 5];
                        let lean = if k == 4 { 0.16 } else { 0. };
                        m.apply(
                            c + v(0.02, 0., 0.034 * k as f32 - 0.03),
                            Quat::from_rotation_x(-lean),
                            |m| {
                                m.block(f, V::Y * tall * 0.5, v(0.16, tall, 0.030), 0.004);
                                m.block(
                                    PAPER,
                                    v(-0.004, tall * 0.5, 0.),
                                    v(0.157, tall - 0.014, 0.023),
                                    0.,
                                );
                            },
                        );
                    }
                    0.23
                } else {
                    for k in 0..4 {
                        plate(m, c + V::Y * 0.022 * k as f32, 0.098);
                    }
                    m.turn(
                        CREAM,
                        c + V::Y * 0.09,
                        20,
                        &[
                            (0., 0.004),
                            (0.035, 0.),
                            (0.075, 0.06),
                            (0.078, 0.07),
                            (0.068, 0.06),
                            (0., 0.02),
                        ],
                    );
                    0.22
                };
            }
        }
        // The counter below: cellar side carries wine crates, buckets and barware so
        // the two dressers flanking the ice chest never look mirror-cloned.
        let c = v(0.03, 1.003, mid);
        if wine {
            match bay {
                0 => {
                    // Wine delivery crate with upright bottles and corkscrew.
                    m.block(OAK, c + v(0., 0.09, -0.05), v(0.36, 0.18, 0.46), 0.008);
                    for a in 0..6 {
                        bottle(
                            m,
                            c + v(
                                -0.07 + 0.14 * (a % 2) as f32,
                                0.06,
                                -0.18 + 0.13 * (a / 2) as f32,
                            ),
                            a + 3,
                        );
                    }
                }
                1 => {
                    // Copper wine cooler with a chilled bottle + bar cloth.
                    m.turn(
                        COPPER,
                        c + V::Z * -0.14,
                        24,
                        &[
                            (0., 0.),
                            (0.08, 0.),
                            (0.09, 0.02),
                            (0.115, 0.24),
                            (0.122, 0.25),
                            (0.108, 0.24),
                            (0., 0.04),
                        ],
                    );
                    m.apply(c + v(0.02, 0.08, -0.14), Quat::from_rotation_z(-0.22), |m| {
                        bottle(m, V::ZERO, 4)
                    });
                    linens(m, c + V::Z * 0.20, 0.28, 0.24, 5, 19);
                }
                2 => {
                    // Tray of polished stemware ready for the dining room.
                    m.block(TIN, c + V::Y * 0.008, v(0.38, 0.014, 0.56), 0.004);
                    for k in 0..10 {
                        let at = c + v(
                            -0.09 + 0.18 * (k % 2) as f32,
                            0.016,
                            -0.21 + 0.105 * (k / 2) as f32,
                        );
                        m.apply(at, Quat::IDENTITY, |m| drink(m, k % 3 == 0));
                    }
                }
                3 => {
                    // Open decanters and a copper funnel on a slate slab.
                    m.block(SLATE, c + V::Y * 0.01, v(0.34, 0.018, 0.48), 0.004);
                    for dz in [-0.12, 0.11] {
                        m.turn(
                            SMOKE,
                            c + v(0., 0.02, dz),
                            22,
                            &[
                                (0., 0.),
                                (0.075, 0.),
                                (0.088, 0.05),
                                (0.072, 0.12),
                                (0.024, 0.18),
                                (0.022, 0.25),
                                (0.032, 0.27),
                                (0.028, 0.27),
                                (0., 0.20),
                            ],
                        );
                    }
                }
                4 => {
                    // Stacked linen napkins and a silver salver.
                    linens(m, c + V::Z * -0.18, 0.30, 0.26, 9, 31);
                    m.apply(c + V::Z * 0.20, yaw(0.2), |m| salver(m, 0.34, 0.44));
                }
                _ => {
                    // Tall service plate stacks at the far end of the cellar counter.
                    for (z, n) in [(-0.22, 12), (0.06, 8), (0.30, 5)] {
                        for k in 0..n {
                            let slip = v(rng.span(-0.006, 0.006), 0.021 * k as f32, z);
                            plate(m, c + slip, 0.135);
                        }
                    }
                }
            }
            continue;
        }
        match bay % 6 {
            0 => {
                for (z, n) in [(-0.24, 14), (0.03, 9), (0.28, 3)] {
                    for k in 0..n {
                        let slip = v(rng.span(-0.006, 0.006), 0.021 * k as f32, z);
                        plate(m, c + slip, 0.135);
                    }
                }
            }
            1 => {
                // Scales with half a pound of something in one pan.
                m.turn(
                    IRON,
                    c,
                    24,
                    &[
                        (0., 0.),
                        (0.13, 0.),
                        (0.13, 0.02),
                        (0.05, 0.05),
                        (0.025, 0.10),
                        (0.02, 0.26),
                        (0., 0.28),
                    ],
                );
                let beam = |z: f32| c + v(0., 0.27 - 0.09 * z, z);
                m.rod(BRONZE, beam(-0.22), beam(0.22), 0.008, 0.008, 9);
                for z in [-0.22, 0.22] {
                    let pan = beam(z) - V::Y * 0.17;
                    for k in 0..3 {
                        m.rod(
                            BRONZE,
                            beam(z),
                            pan + radial(k as f32 * TAU / 3.) * 0.09,
                            0.0015,
                            0.0015,
                            5,
                        );
                    }
                    m.turn(
                        BRONZE,
                        pan,
                        24,
                        &[
                            (0., -0.022),
                            (0.06, -0.016),
                            (0.095, 0.),
                            (0.097, 0.003),
                            (0.06, -0.010),
                            (0., -0.016),
                        ],
                    );
                }
                m.oval(
                    surface("paper", 0xf2ece0, 95, 0),
                    beam(0.22) - V::Y * 0.17,
                    v(0.06, 0.03, 0.06),
                    14,
                );
                m.turn(
                    IRON,
                    beam(-0.22) - V::Y * 0.186,
                    16,
                    &[
                        (0., 0.),
                        (0.026, 0.),
                        (0.026, 0.04),
                        (0.010, 0.05),
                        (0.014, 0.062),
                        (0., 0.066),
                    ],
                );
            }
            2 => {
                // Glasses upside down on a cloth.
                linens(m, c, 0.34, 0.52, 1, 7 + wine as u32);
                for k in 0..14 {
                    let at = c + v(
                        -0.12 + 0.12 * (k % 3) as f32,
                        0.026,
                        -0.21 + 0.10 * (k / 3) as f32,
                    );
                    m.turn(
                        SMOKE,
                        at,
                        14,
                        &[
                            (0.031, 0.),
                            (0.036, 0.05),
                            (0.030, 0.085),
                            (0.005, 0.10),
                            (0.004, 0.17),
                            (0.032, 0.176),
                            (0., 0.178),
                        ],
                    );
                }
            }
            3 => {
                m.block(OAK, c + v(0., 0.07, -0.16), v(0.34, 0.14, 0.42), 0.006);
                for k in 0..15 {
                    let at = c + v(
                        -0.10 + 0.10 * (k % 3) as f32,
                        0.145 + 0.018 * (k % 2) as f32,
                        -0.31 + 0.075 * (k / 3) as f32,
                    );
                    m.oval(food(0xd9b13c, 48), at, v(0.033, 0.031, 0.040), 12);
                }
                mould(m, c + V::Z * 0.27, 0.115);
            }
            4 => {
                // The coffee mill, its drawer not quite shut.
                m.block(OAK, c + v(0., 0.10, -0.12), v(0.19, 0.18, 0.19), 0.008);
                m.block(
                    DARK_OAK,
                    c + v(0.03, 0.055, -0.12),
                    v(0.18, 0.06, 0.13),
                    0.004,
                );
                m.turn(
                    BRONZE,
                    c + v(0., 0.19, -0.12),
                    24,
                    &[
                        (0.05, 0.),
                        (0.05, 0.02),
                        (0.10, 0.08),
                        (0.104, 0.085),
                        (0.09, 0.075),
                        (0., 0.03),
                    ],
                );
                m.arc(
                    IRON,
                    [
                        c + v(0., 0.2, -0.12),
                        c + v(0., 0.33, -0.12),
                        c + v(0.02, 0.31, -0.02),
                        c + v(0.03, 0.31, 0.05),
                    ],
                    0.007,
                    0.007,
                    12,
                );
                m.oval(DARK_OAK, c + v(0.03, 0.335, 0.05), V::splat(0.020), 12);
                for k in 0..5 {
                    m.turn(
                        CHINA,
                        c + v(0.06, 0.036 * k as f32, 0.28),
                        18,
                        &[
                            (0.02, 0.),
                            (0.024, 0.006),
                            (0.040, 0.045),
                            (0.042, 0.052),
                            (0.038, 0.050),
                            (0., 0.012),
                        ],
                    );
                }
            }
            _ => {
                stockpot(m, c + V::Z * -0.17, 0.15, 0.21, true);
                stockpot(m, c + V::Z * 0.19, 0.115, 0.15, false);
            }
        }
    }
    // The pail the last flowers stand in (only on the pastry dresser, matching finishing.rs).
    if !wine {
        m.turn(
            TIN,
            v(0.13, 1.0025, 2.),
            28,
            &[
                (0., 0.),
                (0.085, 0.),
                (0.112, 0.235),
                (0.118, 0.24),
                (0.106, 0.23),
                (0., 0.04),
            ],
        );
    }
}
fn galley(m: &mut Model) {
    let mut rng = Random::new(811);
    for z in [-5.4, 5.4] {
        // Pan rails either side of the lamps, slung from the ceiling.
        for s in [-1., 1.] {
            let a = v(-18.7, 2.36, z + 0.44 * s);
            m.rod(IRON, a, a + V::X * 5.4, 0.013, 0.013, 9);
            for x in [0.1, 2.7, 5.3] {
                m.rod(IRON, a + V::X * x, a + v(x, 2.83, 0.), 0.006, 0.006, 6);
            }
            let rail_hook = |m: &mut Model, p: V| {
                m.arc(
                    IRON,
                    [
                        p + v(0., 0.048, -0.015),
                        p + v(0., 0.062, 0.0),
                        p + v(0., 0.048, 0.015),
                        p + v(0., -0.004, 0.0),
                    ],
                    0.0035,
                    0.003,
                    8,
                );
            };
            for i in 0..13 {
                let hook = a + v(0.32 + i as f32 * 0.405, -0.04, 0.);
                match (i * 5 + (s > 0.) as usize) % 6 {
                    0 | 3 | 4 => {
                        let r = rng.span(0.075, 0.135);
                        pan(m, hook, r, r * rng.span(0.45, 0.85), rng.span(-0.5, 0.5));
                    }
                    1 => {
                        // A ladle hung on an iron S-hook over the rail.
                        rail_hook(m, hook);
                        m.rod(TIN, hook, hook - V::Y * 0.31, 0.005, 0.005, 6);
                        m.turn(
                            TIN,
                            hook - V::Y * 0.36,
                            14,
                            &[
                                (0., 0.),
                                (0.03, 0.006),
                                (0.043, 0.03),
                                (0.045, 0.05),
                                (0.04, 0.03),
                                (0., 0.004),
                            ],
                        );
                    }
                    2 => {
                        rail_hook(m, hook);
                        m.block(TIN, hook - V::Y * 0.34, v(0.082, 0.12, 0.003), 0.001);
                        m.rod(TIN, hook, hook - V::Y * 0.29, 0.005, 0.004, 6);
                    }
                    _ => {
                        rail_hook(m, hook);
                        m.rod(OAK, hook, hook - V::Y * 0.12, 0.011, 0.011, 8);
                        for k in 0..6 {
                            let d = radial(k as f32 * PI / 6.);
                            let top = hook - V::Y * 0.12;
                            m.arc(
                                TIN,
                                [
                                    top,
                                    top - V::Y * 0.10 + d * 0.06,
                                    top - V::Y * 0.24 + d * 0.05,
                                    top - V::Y * 0.24,
                                ],
                                0.0014,
                                0.0014,
                                8,
                            );
                        }
                    }
                }
            }
        }
        // Supper down the middle and along both edges, no two dishes alike.
        let top = 1.002;
        for i in 0..5 {
            let kind = [0, 2, 1, 6, 0, 3, 0, 7, 2, 1][i + if z > 0. { 5 } else { 0 }];
            let at = v(-18.36 + i as f32 * 1.18, top, z + rng.span(-0.05, 0.05));
            m.apply(at, yaw(rng.span(-0.25, 0.25)), |m| dish(m, kind, &mut rng));
        }
        for (i, x) in [-18.25, -17.1, -15.95, -14.55].into_iter().enumerate() {
            for s in [-1., 1.] {
                let kind = [5, 4, 5, 3][(i + (s * z > 0.) as usize) % 4];
                let at = v(x + rng.span(-0.08, 0.08), top, z + 0.55 * s);
                let turn = yaw(HALF_PI - HALF_PI * s + rng.span(-0.12, 0.12));
                m.apply(at, turn, |m| dish(m, kind, &mut rng));
            }
        }
        // Between the dishes somebody is still working.
        let spot = |i: usize| v(-17.77 + i as f32 * 1.18, top, z);
        let flip = z > 0.;
        let c = spot(if flip { 2 } else { 1 });
        m.apply(c, yaw(0.16), |m| {
            m.block(OAK, V::Y * 0.014, v(0.42, 0.028, 0.27), 0.006);
            m.block(STEEL, v(0.05, 0.031, 0.05), v(0.20, 0.003, 0.034), 0.001);
            m.block(
                DARK_OAK,
                v(-0.11, 0.035, 0.05),
                v(0.11, 0.016, 0.022),
                0.005,
            );
            let lemon = surface("wax", 0xe0b63a, 47, 0);
            m.oval(lemon, v(-0.10, 0.055, -0.06), v(0.036, 0.027, 0.027), 14);
            for i in 0..5 {
                let x = 0.0 + i as f32 * 0.027;
                m.apply(v(x, 0.036, -0.06), Quat::from_rotation_z(1.1), |m| {
                    m.disc(lemon, V::ZERO, 0.026, 0.004, 14)
                });
            }
        });
        let c = spot(if flip { 0 } else { 3 });
        for (i, (x, z)) in [(-0.1, -0.05), (0.0, 0.06), (0.09, -0.04)]
            .into_iter()
            .enumerate()
        {
            bottle(m, c + v(x, 0., z), i as u32 + flip as u32);
        }
        glass(m, c + v(0.17, 0., 0.10), true);
        linens(
            m,
            spot(if flip { 3 } else { 2 }),
            0.30,
            0.22,
            7,
            5 + flip as u32,
        );
        let c = spot(if flip { 1 } else { 0 });
        m.turn(
            CREAM,
            c,
            28,
            &[
                (0., 0.004),
                (0.07, 0.),
                (0.075, 0.012),
                (0.135, 0.10),
                (0.142, 0.13),
                (0.134, 0.13),
                (0.12, 0.09),
                (0., 0.03),
            ],
        );
        m.rod(
            OAK,
            c + v(0.02, 0.05, 0.),
            c + v(0.19, 0.20, 0.07),
            0.009,
            0.007,
            8,
        );
        // Orders on a spike, and flour nobody has wiped up.
        let c = spot(1) + v(0.30, 0., 0.20);
        m.disc(IRON, c + V::Y * 0.006, 0.04, 0.012, 16);
        m.rod(IRON, c, c + V::Y * 0.14, 0.002, 0.001, 6);
        for i in 0..6 {
            sheet(
                m,
                PAPER,
                c + V::Y * (0.02 + i as f32 * 0.008),
                v(0.075, 0.0008, 0.12),
                i as f32 * 0.4,
            );
        }
    }

    // The range stands against the ballroom wall.
    let wall = -10.17;
    m.apply(v(wall, 0., -5.82), yaw(-HALF_PI), |m| {
        let stove = surface("enamel", 0x2f373c, 34, 24);
        solid(m, v(0., 0.47, 0.39), v(2.2, 0.94, 0.78));
        m.block(stove, v(0., 0.49, 0.38), v(2.2, 0.78, 0.72), 0.014);
        m.block(IRON, v(0., 0.05, 0.36), v(2.1, 0.10, 0.60), 0.006);
        m.block(TIN, v(0., 0.905, 0.39), v(2.26, 0.045, 0.80), 0.012);
        for i in 0..3 {
            let x = (i as f32 - 1.) * 0.70;
            // Burner grates on the range top.
            m.block(IRON, v(x, 0.931, 0.39), v(0.56, 0.010, 0.56), 0.003);
            m.block(stove, v(x, 0.50, 0.755), v(0.62, 0.50, 0.034), 0.016);
            // Brass frame bead makes each oven door legible against the dark cast iron.
            m.apply(v(x, 0.50, 0.768), Quat::IDENTITY, |m| {
                surround(m, BRONZE, 0.56, 0.44, 0.012, 0.008)
            });
            m.block(CREAM, v(x, 0.60, 0.775), v(0.15, 0.055, 0.006), 0.006);
            m.rod(
                STEEL,
                v(x - 0.22, 0.70, 0.81),
                v(x + 0.22, 0.70, 0.81),
                0.010,
                0.010,
                10,
            );
            for s in [-1., 1.] {
                m.rod(
                    BRONZE,
                    v(x + 0.2 * s, 0.70, 0.77),
                    v(x + 0.2 * s, 0.70, 0.81),
                    0.008,
                    0.008,
                    8,
                );
            }
            for k in 0..3 {
                let c = v(x + (k as f32 - 1.) * 0.17, 0.835, 0.75);
                m.apply(c, Quat::from_rotation_x(HALF_PI), |m| {
                    m.disc(BRONZE, V::Y * 0.02, 0.024, 0.032, 14)
                });
            }
        }
        // Towel rail with one cloth still damp.
        m.rod(
            BRONZE,
            v(-1.08, 0.88, 0.86),
            v(1.08, 0.88, 0.86),
            0.012,
            0.012,
            10,
        );
        for (x, f) in [(-0.46, CLOTH), (0.62, STRIPE)] {
            m.grid(f, 12, 10, false, |u, t| {
                let y = 0.895 - 0.42 * (2. * t - 1.).abs();
                let side = if t < 0.5 { 0.018 } else { -0.018 };
                v(
                    x + (u - 0.5) * 0.30,
                    y - 0.03 * u * (2. * t - 1.).abs(),
                    0.86 + side * (1. - (1. - (2. * t - 1.).abs() * 6.).max(0.))
                        + 0.008 * (u * 19.).sin(),
                )
            });
        }
        stockpot(m, v(-0.74, 0.93, 0.36), 0.19, 0.28, true);
        stockpot(m, v(-0.18, 0.93, 0.46), 0.14, 0.17, false);
        stockpot(m, v(0.42, 0.93, 0.32), 0.17, 0.22, true);
        // Active gas burner jets flickering beneath the boiling stockpots on the range.
        let gas = surface("flame", 0x62a8ff, 12, 0).lit(6);
        for &(bx, bz, r) in &[(-0.74, 0.36, 0.155_f32), (-0.18, 0.46, 0.125_f32)] {
            for k in 0..10 {
                let a = k as f32 * TAU / 10.;
                m.oval(
                    gas,
                    v(bx + a.cos() * r, 0.942, bz + a.sin() * r),
                    v(0.011, 0.022, 0.011),
                    6,
                );
            }
        }
        // Dark simmering stock inside the open pot with a ladle resting out its rim.
        let broth = surface("wax", 0x5c2610, 12, 0);
        m.disc(broth, v(-0.18, 1.065, 0.46), 0.132, 0.008, 22);
        m.rod(TIN, v(-0.18, 1.02, 0.46), v(-0.04, 1.24, 0.56), 0.005, 0.005, 6);
        m.turn(
            IRON,
            v(0.84, 0.93, 0.45),
            24,
            &[
                (0., 0.),
                (0.12, 0.),
                (0.15, 0.045),
                (0.145, 0.045),
                (0.115, 0.006),
                (0., 0.006),
            ],
        );
        m.rod(
            IRON,
            v(0.92, 0.965, 0.55),
            v(1.05, 0.99, 0.75),
            0.012,
            0.010,
            8,
        );
        // Hood, blackened under its lip.
        m.grid(TIN, 1, 1, false, |u, t| {
            v(
                (u - 0.5) * mix(2.3, 1.0, t),
                2.44 + 0.62 * t,
                mix(0.86, 0.34, t),
            )
        });
        for s in [-1., 1.] {
            m.grid(TIN, 1, 1, false, |u, t| {
                let k = if s > 0. { 1. - u } else { u };
                v(
                    s * 0.5 * mix(2.3, 1.0, t),
                    2.44 + 0.62 * t,
                    k * mix(0.86, 0.34, t),
                )
            });
        }
        m.block(BRONZE, v(0., 2.42, 0.44), v(2.34, 0.05, 0.90), 0.010);
        // Recessed grease baffle inside the hood lip, and a flue reaching all the way to the 5.17 m ceiling.
        m.block(IRON, v(0., 2.455, 0.44), v(2.24, 0.018, 0.82), 0.004);
        m.block(IRON, v(0., 4.13, 0.18), v(0.96, 2.16, 0.32), 0.008);
        m.block(BRONZE, v(0., 5.16, 0.18), v(1.04, 0.04, 0.38), 0.006);
    });
    // Chalkboard and the rail of tickets still to go out.
    m.apply(v(wall, 0., -2.9), yaw(-HALF_PI), |m| {
        let chalk = surface("paper", 0xd6d2c4, 92, 0);
        m.block(SLATE, v(0., 1.86, 0.018), v(0.86, 0.72, 0.012), 0.002);
        m.apply(v(0., 1.86, 0.012), Quat::IDENTITY, |m| {
            surround(m, OAK, 0.86, 0.72, 0.045, 0.028)
        });
        // Small chalk tray under the slate with two stubs of chalk.
        m.block(OAK, v(0., 1.48, 0.055), v(0.86, 0.020, 0.068), 0.004);
        m.rod(chalk, v(-0.24, 1.498, 0.062), v(-0.17, 1.498, 0.065), 0.006, 0.006, 7);
        m.rod(chalk, v(-0.12, 1.498, 0.066), v(-0.07, 1.498, 0.062), 0.006, 0.006, 7);
        // Slim handwritten chalk menu strokes instead of a blocky pixel grid.
        m.block(chalk, v(0., 2.14, 0.0252), v(0.32, 0.011, 0.0008), 0.);
        m.block(chalk, v(0., 2.115, 0.0252), v(0.68, 0.003, 0.0008), 0.);
        let lines: &[(f32, &[f32], f32)] = &[
            (2.05, &[0.14, 0.11, 0.09], 0.055),
            (1.98, &[0.18, 0.08, 0.12], 0.042),
            (1.91, &[0.11, 0.16, 0.07], 0.058),
            (1.84, &[0.15, 0.13], 0.048),
            (1.77, &[0.09, 0.17, 0.10], 0.052),
            (1.70, &[0.16, 0.09, 0.11], 0.046),
            (1.63, &[0.12, 0.14], 0.050),
        ];
        for (row, &(y, words, tally)) in lines.iter().enumerate() {
            let mut x = -0.35;
            for (k, &w) in words.iter().enumerate() {
                let h = 0.0065 + 0.002 * ((row + k) % 2) as f32;
                m.block(chalk, v(x + w * 0.5, y, 0.0252), v(w, h, 0.0008), 0.);
                x += w + 0.024;
            }
            m.block(chalk, v(0.31 - tally * 0.5, y, 0.0252), v(tally, 0.0065, 0.0008), 0.);
        }
        m.block(STEEL, v(0., 1.36, 0.022), v(1.0, 0.040, 0.020), 0.005);
        for i in 0..7 {
            let x = -0.44 + i as f32 * 0.142;
            let long = 0.13 + 0.05 * (i % 3) as f32;
            m.apply(v(x, 1.355, 0.034), Quat::from_rotation_x(-0.10), |m| {
                m.block(PAPER, v(0., -long * 0.5, 0.), v(0.092, long, 0.0008), 0.);
                for k in 0..4 {
                    let w = 0.066 - 0.012 * ((k + i) % 3) as f32;
                    m.block(
                        PRINT,
                        v(-0.004, -0.035 - 0.02 * k as f32, 0.001),
                        v(w, 0.004, 0.0006),
                        0.,
                    );
                }
            });
        }
    });
    m.apply(v(wall, 3.05, -2.9), yaw(-HALF_PI), |m| dial(m, 0.24));
    // Aprons hung on the clear north tile wall, well clear of the (-10,-8) corner column.
    m.apply(v(-11.35, 0., -7.83), Quat::IDENTITY, |m| {
        m.block(OAK, v(0., 1.82, 0.016), v(0.42, 0.075, 0.030), 0.005);
        for (x, f) in [(-0.12, CLOTH), (0.12, STRIPE)] {
            m.rod(BRONZE, v(x, 1.81, 0.02), v(x, 1.83, 0.075), 0.007, 0.009, 8);
            m.grid(f, 16, 12, false, |u, t| {
                let w = 0.05 + 0.22 * t.powf(0.6);
                v(
                    x + (u - 0.5) * w,
                    1.82 - 0.86 * t,
                    0.05 + 0.020 * (u * 14. + 2. * t).sin() * t,
                )
            });
        }
    });
    // Steel shelves of trays, glasses and clean linen, clear of the (-10, 4.1) column.
    m.apply(v(wall, 0., 5.45), yaw(-HALF_PI), |m| {
        solid(m, v(0., 0.95, 0.24), v(1.36, 1.9, 0.46));
        for x in [-0.66, 0.66] {
            for z in [0.03, 0.45] {
                m.rod(TIN, v(x, 0., z), v(x, 1.92, z), 0.014, 0.014, 8);
            }
        }
        for (i, y) in [0.24, 0.80, 1.34, 1.88].into_iter().enumerate() {
            m.block(TIN, v(0., y, 0.24), v(1.36, 0.022, 0.46), 0.006);
            match i {
                0 => {
                    for k in 0..3 {
                        let c = v(-0.42 + k as f32 * 0.42, y + 0.15, 0.24);
                        m.block(OAK, c, v(0.36, 0.26, 0.36), 0.008);
                        for a in 0..4 {
                            bottle(
                                m,
                                c + v(
                                    (a % 2) as f32 * 0.14 - 0.07,
                                    0.0,
                                    (a / 2) as f32 * 0.14 - 0.07,
                                ),
                                a,
                            );
                        }
                    }
                }
                1 => {
                    linens(m, v(-0.42, y + 0.01, 0.24), 0.38, 0.32, 11, 21);
                    linens(m, v(0.02, y + 0.01, 0.22), 0.36, 0.32, 8, 22);
                    linens(m, v(0.44, y + 0.01, 0.25), 0.36, 0.32, 13, 23);
                }
                2 => {
                    for k in 0..12 {
                        let c = v(
                            -0.55 + (k % 6) as f32 * 0.10,
                            y + 0.011,
                            0.14 + (k / 6) as f32 * 0.13,
                        );
                        m.turn(GLASS, c, 12, &[(0.026, 0.), (0.030, 0.10), (0.034, 0.12)]);
                    }
                    for k in 0..5 {
                        let turn = Quat::from_rotation_z(0.06 + 0.02 * k as f32);
                        m.apply(v(0.24 + k as f32 * 0.055, y + 0.19, 0.22), turn, |m| {
                            m.block(TIN, V::ZERO, v(0.010, 0.36, 0.40), 0.004)
                        });
                    }
                }
                _ => {
                    stockpot(m, v(-0.40, y + 0.011, 0.24), 0.17, 0.24, false);
                    stockpot(m, v(0.34, y + 0.011, 0.24), 0.14, 0.18, true);
                }
            }
        }
    });
    // Pastry on one side of the aisle, vegetables on the other.
    for s in [-1., 1.] {
        m.apply(v(-20.0, 0., 2.75 * s), yaw(0.03 * s), |m| {
            solid(m, v(0., 0.45, 0.), v(1.9, 0.9, 0.82));
            for i in 0..6 {
                let z = -0.345 + 0.138 * i as f32;
                m.block(
                    OAK,
                    v(0.01 * (i % 2) as f32, 0.875, z),
                    v(1.88, 0.07, 0.136),
                    0.006,
                );
            }
            m.block(DARK_OAK, v(0., 0.775, 0.), v(1.70, 0.11, 0.66), 0.008);
            m.block(OAK, v(0., 0.20, 0.), v(1.66, 0.030, 0.62), 0.006);
            for (x, z) in [(-0.80, -0.3), (0.80, -0.3), (-0.80, 0.3), (0.80, 0.3)] {
                m.turn(
                    DARK_OAK,
                    v(x, 0., z),
                    16,
                    &[
                        (0., 0.),
                        (0.026, 0.),
                        (0.032, 0.06),
                        (0.044, 0.10),
                        (0.044, 0.28),
                        (0.030, 0.32),
                        (0.046, 0.56),
                        (0.040, 0.72),
                        (0., 0.72),
                    ],
                );
            }
            let top = 0.911;
            if s > 0. {
                pastry(m, top, &mut rng);
            } else {
                greens(m, top, &mut rng);
            }
        });
    }
    // Two deep sinks under the terrace wall, and what is still to be washed.
    m.apply(v(-15.4, 0., -7.83), Quat::IDENTITY, |m| {
        solid(m, v(0., 0.45, 0.32), v(2.3, 0.9, 0.64));
        for x in [-0.56, 0.56] {
            for (at, size) in [
                (v(x, 0.71, 0.61), v(1.08, 0.40, 0.045)),
                (v(x, 0.71, 0.05), v(1.08, 0.40, 0.045)),
                (v(x - 0.52, 0.71, 0.33), v(0.045, 0.40, 0.56)),
                (v(x + 0.52, 0.71, 0.33), v(0.045, 0.40, 0.56)),
                (v(x, 0.53, 0.33), v(1.06, 0.04, 0.56)),
            ] {
                m.block(CHINA, at, size, 0.016);
            }
            // Rectangular basin water filling the porcelain sink cleanly.
            m.block(
                surface("crystal", 0x8ea8a6, 8, 12).alpha(65),
                v(x, 0.77, 0.33),
                v(0.99, 0.006, 0.51),
                0.,
            );
            m.rod(BRONZE, v(x, 1.10, 0.0), v(x, 1.10, 0.10), 0.016, 0.016, 10);
            m.arc(
                BRONZE,
                [
                    v(x, 1.10, 0.08),
                    v(x, 1.36, 0.10),
                    v(x, 1.36, 0.32),
                    v(x, 1.13, 0.31),
                ],
                0.013,
                0.012,
                14,
            );
            for t in [-1., 1.] {
                m.rod(
                    BRONZE,
                    v(x + 0.09 * t, 1.10, 0.05),
                    v(x + 0.09 * t, 1.16, 0.05),
                    0.009,
                    0.009,
                    8,
                );
                m.oval(
                    CHINA,
                    v(x + 0.09 * t, 1.165, 0.05),
                    v(0.022, 0.010, 0.022),
                    10,
                );
            }
            for z in [0.08, 0.58] {
                m.block(TIN, v(x * 1.9, 0.26, z), v(0.05, 0.52, 0.05), 0.006);
            }
        }
        for i in 0..9 {
            let c = v(-0.62 + rng.span(-0.02, 0.02), 0.555 + 0.021 * i as f32, 0.30);
            plate(m, c, 0.125);
        }
        for i in 0..5 {
            let lean = Quat::from_rotation_x(1.25);
            m.apply(
                v(0.42 + 0.05 * i as f32, 0.67, 0.33),
                yaw(HALF_PI) * lean,
                |m| plate(m, V::ZERO, 0.115),
            );
        }
    });
    // A tall rack of baking sheets on castors.
    m.apply(v(-18.1, 0., 8.45), yaw(0.10), |m| {
        solid(m, v(0., 0.88, 0.), v(0.54, 1.76, 0.62));
        for (x, z) in [(-0.25, -0.29), (0.25, -0.29), (-0.25, 0.29), (0.25, 0.29)] {
            m.rod(TIN, v(x, 0.10, z), v(x, 1.76, z), 0.012, 0.012, 8);
            m.apply(v(x, 0.05, z), Quat::from_rotation_z(HALF_PI), |m| {
                m.disc(RUBBER, V::ZERO, 0.05, 0.024, 16)
            });
        }
        for i in 0..11 {
            let y = 0.22 + 0.14 * i as f32;
            for x in [-0.25, 0.25] {
                m.rod(
                    TIN,
                    v(x, y - 0.012, -0.29),
                    v(x, y - 0.012, 0.29),
                    0.006,
                    0.006,
                    6,
                );
            }
            if [3, 8].contains(&i) {
                continue;
            }
            m.block(
                TIN,
                v(0., y, 0.02 * (i % 3) as f32),
                v(0.49, 0.012, 0.58),
                0.005,
            );
            for k in 0..12 {
                if rng.unit() < 0.2 {
                    continue;
                }
                let c = v(
                    -0.17 + 0.113 * (k % 4) as f32,
                    y + 0.022,
                    -0.18 + 0.18 * (k / 4) as f32,
                );
                let f = [food(0xc08a45, 62), food(0xd3a765, 66), food(0x7a4526, 58)][i % 3];
                m.oval(f, c, v(0.043, 0.026, 0.050), 9);
            }
        }
    });
    // A bus cart on its way back from the ballroom.
    m.apply(v(-13.2, 0., 8.25), yaw(-0.14), |m| {
        solid(m, v(0., 0.46, 0.), v(0.94, 0.92, 0.54));
        for (x, z) in [(-0.42, 0.22), (0.42, 0.22), (-0.42, -0.22), (0.42, -0.22)] {
            m.rod(TIN, v(x, 0.06, z), v(x, 0.96, z), 0.012, 0.012, 9);
            m.apply(v(x, 0.05, z), Quat::from_rotation_z(HALF_PI), |m| {
                m.disc(RUBBER, V::ZERO, 0.05, 0.022, 18)
            });
        }
        for y in [0.20, 0.52, 0.86] {
            m.block(TIN, v(0., y, 0.), v(0.90, 0.016, 0.50), 0.006);
        }
        for (x, y, n) in [
            (-0.27, 0.87, 11),
            (0.05, 0.87, 6),
            (-0.2, 0.53, 14),
            (0.16, 0.53, 9),
        ] {
            for i in 0..n {
                let c = v(x + rng.span(-0.008, 0.008), y + 0.019 * i as f32, 0.02);
                plate(m, c, 0.13);
            }
        }
        for i in 0..9 {
            let c = v(
                0.24 + 0.075 * (i % 3) as f32,
                0.868,
                -0.14 + 0.11 * (i / 3) as f32,
            );
            glass(m, c, i % 4 == 1);
        }
        linens(m, v(0., 0.21, 0.), 0.44, 0.36, 7, 41);
    });
    // Sacks and churns by the dresser, clear of the south dresser end at z = 7.60.
    let burlap = surface("linen", 0xb69c72, 86, 0);
    for (x, z, tall) in [
        (-23.2, 8.2, 0.56),
        (-22.72, 8.36, 0.50),
        (-23.32, 7.86, 0.44),
    ] {
        let c = v(x, 0., z);
        solid(m, c + V::Y * tall * 0.5, v(0.42, tall, 0.40));
        m.grid(burlap, 28, 14, true, |u, t| {
            let waist = 1. - 0.75 * ((t - 0.80) / 0.20).max(0.).powf(0.7);
            let sag = 0.21 + 0.045 * (t * PI).sin();
            let fold = 1. + 0.05 * (u * TAU * 9. + t * 4.).sin() * t;
            let lip = if t > 0.93 { 0.05 } else { 0. };
            c + radial(u * TAU) * (sag * waist + lip) * fold * v(1., 0., 0.86) + V::Y * tall * t
        });
        m.ring(IVORY, c + V::Y * tall * 0.925, 0.055, 0.008, 14);
    }
    for (x, z) in [(-21.9, 8.45), (-21.52, 8.30)] {
        let c = v(x, 0., z);
        solid(m, c + V::Y * 0.33, v(0.32, 0.66, 0.32));
        m.turn(
            TIN,
            c,
            28,
            &[
                (0., 0.01),
                (0.155, 0.),
                (0.16, 0.02),
                (0.16, 0.42),
                (0.145, 0.48),
                (0.095, 0.55),
                (0.095, 0.62),
                (0.125, 0.66),
                (0.115, 0.67),
                (0.04, 0.675),
                (0.03, 0.70),
                (0., 0.70),
            ],
        );
        for y in [0.10, 0.40] {
            m.ring(TIN, c + V::Y * y, 0.161, 0.006, 28);
        }
    }
    // The extractor crosses over the dressers and leaves through the wall.
    let duct = v(-23.42, 4.32, 0.5);
    m.rod(TIN, duct - V::Z * 8.4, duct + V::Z * 8.4, 0.24, 0.24, 30);
    for i in 0..13 {
        let c = duct + V::Z * (1.36 * (i as f32 - 6.));
        m.rod(TIN, c - V::Z * 0.022, c + V::Z * 0.022, 0.256, 0.256, 30);
        if i % 3 == 0 {
            for s in [-1., 1.] {
                m.rod(
                    IRON,
                    c + V::X * 0.262 * s,
                    c + v(0.262 * s, 0.86, 0.),
                    0.006,
                    0.006,
                    6,
                );
            }
        }
    }
    for z in [-3.1, 4.1] {
        let c = v(duct.x, 0., z);
        m.rod(TIN, c + V::Y * 3.98, c + V::Y * 4.3, 0.15, 0.17, 24);
        m.turn(
            TIN,
            c + V::Y * 3.80,
            28,
            &[
                (0.27, 0.),
                (0.28, 0.012),
                (0.155, 0.19),
                (0.13, 0.19),
                (0.25, 0.01),
            ],
        );
    }
    // Rotas, suppliers and one apology, flush on clear wall stretches away from the dresser and arch.
    m.apply(v(-23.79, 1.72, 8.24), yaw(HALF_PI), |m| {
        notices(m, 0.95, 0.75, 317)
    });
    m.apply(v(wall, 1.72, 3.00), yaw(-HALF_PI), |m| {
        notices(m, 1.05, 0.80, 911)
    });
    // Slats keep a cook's feet off the tiles in front of the range.
    for i in 0..9 {
        let x = -11.10 - 0.082 * i as f32;
        m.block(OAK, v(x, 0.032, -5.82), v(0.058, 0.020, 2.0), 0.005);
    }
    for z in [-6.7, -5.82, -4.94] {
        m.block(DARK_OAK, v(-11.43, 0.012, z), v(0.72, 0.022, 0.05), 0.004);
    }
    // The ice chest fills the gap between the dressers.
    m.apply(v(-23.86, 0., 0.37), yaw(HALF_PI), |m| {
        solid(m, v(0., 1.05, 0.36), v(1.86, 2.1, 0.74));
        m.block(OAK, v(0., 1.08, 0.35), v(1.80, 1.92, 0.66), 0.012);
        m.block(DARK_OAK, v(0., 0.06, 0.36), v(1.72, 0.12, 0.62), 0.006);
        m.block(DARK_OAK, v(0., 2.065, 0.36), v(1.90, 0.07, 0.76), 0.018);
        for (x, y, w, h) in [
            (-0.59, 1.66, 0.54, 0.62),
            (0., 1.66, 0.54, 0.62),
            (0.59, 1.66, 0.54, 0.62),
            (-0.59, 0.74, 0.54, 1.10),
            (0., 0.74, 0.54, 1.10),
            (0.59, 0.74, 0.54, 1.10),
        ] {
            m.block(OAK, v(x, y, 0.695), v(w, h, 0.045), 0.012);
            m.block(
                DARK_OAK,
                v(x, y, 0.716),
                v(w - 0.13, h - 0.13, 0.010),
                0.004,
            );
            m.block(OAK, v(x, y, 0.720), v(w - 0.17, h - 0.17, 0.012), 0.005);
            for t in [-1., 1.] {
                let c = v(x - 0.5 * w + 0.03, y + t * (0.5 * h - 0.12), 0.722);
                m.block(TIN, c, v(0.085, 0.045, 0.012), 0.004);
                m.rod(
                    TIN,
                    c - V::Y * 0.026 - V::X * 0.03,
                    c + V::Y * 0.026 - V::X * 0.03,
                    0.009,
                    0.009,
                    8,
                );
            }
            let c = v(x + 0.5 * w - 0.045, y, 0.725);
            m.block(TIN, c, v(0.055, 0.10, 0.014), 0.005);
            m.rod(
                TIN,
                c + v(0.005, 0.01, 0.022),
                c + v(-0.085, 0.004, 0.034),
                0.008,
                0.010,
                9,
            );
        }
        m.block(TIN, v(0., 1.315, 0.712), v(0.34, 0.052, 0.006), 0.002);
        // Whatever has no other home goes on top.
        stockpot(m, v(-0.55, 2.10, 0.36), 0.19, 0.27, true);
        m.block(OAK, v(0.52, 2.21, 0.36), v(0.50, 0.21, 0.36), 0.006);
        for i in 0..4 {
            let c = v(0.02 + 0.006 * i as f32, 2.108 + 0.030 * i as f32, 0.36);
            m.disc(TIN, c, 0.16 - 0.012 * i as f32, 0.022, 26);
        }
    });
    // A butcher's block, dished by fifty years of the same cleaver.
    m.apply(v(-21.1, 0., 0.32), yaw(0.12), |m| {
        solid(m, v(0., 0.43, 0.), v(0.78, 0.86, 0.78));
        for (x, z) in [(-0.29, -0.29), (0.29, -0.29), (-0.29, 0.29), (0.29, 0.29)] {
            m.block(DARK_OAK, v(x, 0.26, z), v(0.105, 0.52, 0.105), 0.012);
        }
        m.block(IRON, v(0., 0.58, 0.), v(0.765, 0.032, 0.765), 0.004);
        m.block(IRON, v(0., 0.80, 0.), v(0.765, 0.032, 0.765), 0.004);
        for i in 0..36 {
            let (x, z) = ((i % 6) as f32 - 2.5, (i / 6) as f32 - 2.5);
            let dish = 0.022 * (1. - (x * x + z * z) / 13.).max(0.);
            let f = [
                OAK,
                surface("oak", 0x94683f, 62, 0),
                surface("oak", 0x6c4428, 60, 0),
            ];
            let tall = 0.36 - dish;
            m.block(
                f[(i * 7 / 3) % 3],
                v(x * 0.125, 0.50 + tall * 0.5, z * 0.125),
                v(0.123, tall, 0.123),
                0.003,
            );
        }
        m.apply(
            v(0.10, 0.875, 0.08),
            yaw(0.6) * Quat::from_rotation_x(-0.10),
            |m| {
                m.block(STEEL, v(0., 0., 0.), v(0.21, 0.005, 0.10), 0.001);
                m.block(DARK_OAK, v(0.18, 0., -0.03), v(0.15, 0.022, 0.030), 0.007);
            },
        );
        m.block(
            food(0x8f3f37, 40),
            v(-0.16, 0.875, -0.12),
            v(0.19, 0.055, 0.12),
            0.024,
        );
        m.block(CREAM, v(-0.16, 0.880, -0.066), v(0.18, 0.045, 0.016), 0.007);
        // Iron side towel bar holding the butcher's apron cloth instead of floating in air.
        m.rod(IRON, v(0.415, 0.80, -0.17), v(0.415, 0.80, 0.17), 0.007, 0.007, 8);
        for dz in [-0.15, 0.15] {
            m.rod(IRON, v(0.375, 0.80, dz), v(0.415, 0.80, dz), 0.006, 0.006, 6);
        }
        m.apply(v(0.415, 0.79, 0.), yaw(HALF_PI), |m| {
            m.grid(CLOTH, 10, 10, false, |u, t| {
                let y = 0.014 - 0.34 * (2. * t - 1.).abs();
                let side = if t < 0.5 { 0.012 } else { -0.012 };
                v(
                    (u - 0.5) * 0.22,
                    y,
                    side * (1. - (1. - (2. * t - 1.).abs() * 6.).max(0.))
                        + 0.005 * (u * 15.).sin(),
                )
            });
        });
    });
    // Galvanized rinse bucket with damp towel (wet tile spills are shaded natively in stonework.wgsl).
    let bucket_water = surface("crystal", 0x8ea8a6, 8, 12).alpha(65);
    m.apply(v(-18.88, 0., 2.18), yaw(-0.4), |m| {
        m.turn(
            TIN,
            V::ZERO,
            24,
            &[
                (0., 0.01),
                (0.115, 0.),
                (0.155, 0.26),
                (0.162, 0.265),
                (0.148, 0.25),
                (0.135, 0.21),
                (0., 0.21),
            ],
        );
        m.disc(bucket_water, v(0., 0.215, 0.), 0.136, 0.004, 20);
        // Damp striped cloth slung casually over the rinse bucket rim.
        m.grid(STRIPE, 10, 10, false, |u, t| {
            let a = (u - 0.5) * 0.9;
            let r = if t < 0.4 { 0.135 + 0.06 * t } else { 0.172 + 0.018 * (t - 0.4) };
            let y = if t < 0.35 {
                0.22 + 0.055 * (t / 0.35)
            } else {
                0.275 - 0.20 * ((t - 0.35) / 0.65)
            };
            v(a.cos() * r, y, a.sin() * r)
        });
    });
    // Rumpled chef's cloth draped cleanly over the near west edge of the foreground south marble buffet.
    m.apply(v(-19.05, 1.006, 5.18), yaw(0.08), |m| {
        m.grid(STRIPE, 10, 12, false, |u, t| {
            let (s, x, y) = if t < 0.42 {
                let k = t / 0.42;
                (u - 0.5, 0.24 * (1. - k) - 0.02 * k, 0.008 + 0.010 * (u * 9. + k * 4.).sin().abs())
            } else {
                let k = (t - 0.42) / 0.58;
                (u - 0.5, -0.025 - 0.012 * (u * 7. + k * 5.).sin().abs(), 0.006 - 0.27 * k)
            };
            v(x, y, s * 0.30 + 0.02 * (t * 6.).sin())
        });
    });
    let c = v(-10.55, 0., 8.28);
    solid(m, c + V::Y * 0.17, v(0.36, 0.34, 0.36));
    m.turn(
        TIN,
        c,
        24,
        &[
            (0., 0.012),
            (0.115, 0.),
            (0.155, 0.30),
            (0.162, 0.305),
            (0.15, 0.29),
            (0.11, 0.05),
            (0., 0.05),
        ],
    );
    m.arc(
        IRON,
        [
            c + v(-0.155, 0.29, 0.),
            c + v(-0.16, 0.10, 0.2),
            c + v(0.16, 0.10, 0.2),
            c + v(0.155, 0.29, 0.),
        ],
        0.004,
        0.004,
        14,
    );
    m.rod(
        OAK,
        c + v(0.03, 0.10, 0.02),
        c + v(0.33, 1.52, 0.30),
        0.013,
        0.012,
        9,
    );
    for i in 0..22 {
        let a = i as f32 * 2.4;
        let from = c + v(0.03, 0.17, 0.02);
        m.arc(
            CORD,
            [
                from,
                from + radial(a) * 0.05 + V::Y * 0.02,
                from + radial(a) * 0.09 - V::Y * 0.05,
                from + radial(a) * 0.10 - V::Y * 0.12,
            ],
            0.008,
            0.005,
            6,
        );
    }
}

fn plate(m: &mut Model, c: V, r: f32) {
    m.turn(
        CHINA,
        c,
        (r * 240.).clamp(24., 40.) as usize,
        &[
            (r * 0.55, 0.),
            (r * 0.62, 0.004),
            (r, 0.016),
            (r, 0.020),
            (r * 0.66, 0.008),
            (0., 0.007),
        ],
    );
}
/// Dough, flour and the tools to work it, left mid-batch.
fn pastry(m: &mut Model, top: f32, rng: &mut Random) {
    let dough = food(0xe4d3a8, 72);
    let flour = surface("paper", 0xf2ece0, 95, 0);
    m.grid(dough, 30, 8, true, |u, t| {
        let r = 0.19 * (1. - t * t).max(0.).sqrt() * (1. + 0.06 * (u * TAU * 3.).sin());
        v(-0.36, top, 0.02) + radial(u * TAU) * r * v(1.3, 0., 0.9) + V::Y * 0.018 * t
    });
    m.apply(
        v(-0.30, top + 0.045, 0.05),
        yaw(0.5) * Quat::from_rotation_z(HALF_PI),
        |m| {
            m.turn(
                OAK,
                V::ZERO,
                18,
                &[
                    (0., -0.24),
                    (0.013, -0.24),
                    (0.016, -0.17),
                    (0.012, -0.155),
                    (0.028, -0.15),
                    (0.028, 0.15),
                    (0.012, 0.155),
                    (0.016, 0.17),
                    (0.013, 0.24),
                    (0., 0.24),
                ],
            );
        },
    );
    for i in 0..9 {
        let c = v(
            0.06 + 0.085 * (i % 3) as f32,
            top + 0.012,
            -0.10 + 0.095 * (i / 3) as f32,
        );
        m.disc(
            dough,
            c + v(rng.span(-0.006, 0.006), 0., 0.),
            0.033,
            0.018,
            16,
        );
    }
    m.turn(
        CREAM,
        v(-0.75, top, -0.20),
        28,
        &[
            (0., 0.004),
            (0.06, 0.),
            (0.13, 0.10),
            (0.136, 0.12),
            (0.125, 0.115),
            (0., 0.075),
        ],
    );
    m.disc(flour, v(-0.75, top + 0.085, -0.20), 0.11, 0.012, 22);
    for _ in 0..46 {
        let p = v(rng.span(-0.7, 0.6), top + 0.001, rng.span(-0.34, 0.34));
        m.oval(flour, p, v(1., 0.12, 0.8) * rng.span(0.004, 0.017), 6);
    }
    // Active simmering copper marmite on a cast-iron trivet, lid propped askew and ladle sticking out.
    let broth = surface("wax", 0x5c2610, 12, 0);
    m.ring(IRON, v(0.56, top + 0.010, 0.02), 0.165, 0.010, 22);
    stockpot(m, v(0.56, top + 0.018, 0.02), 0.175, 0.22, false);
    m.disc(broth, v(0.56, top + 0.205, 0.02), 0.164, 0.008, 22);
    // Copper lid leaned crooked across the rear rim so steam escapes cleanly, clear of the ladle.
    m.apply(v(0.50, top + 0.248, -0.07), Quat::from_rotation_x(-0.22) * yaw(0.35), |m| {
        m.disc(COPPER, V::ZERO, 0.175, 0.012, 24);
        m.oval(BRONZE, V::Y * 0.024, v(0.022, 0.016, 0.022), 10);
    });
    m.rod(TIN, v(0.60, top + 0.17, 0.07), v(0.75, top + 0.37, 0.18), 0.0055, 0.0055, 6);
    // Rumpled flour-dusted linen dish towel draped cleanly outside the 0.94 m oak table edge.
    m.grid(CLOTH, 12, 12, false, |u, t| {
        let (x, y) = if t < 0.45 {
            let k = t / 0.45;
            (0.68 + 0.29 * k, top + 0.008 + 0.012 * (u * 8. + k * 5.).sin().abs())
        } else {
            let k = (t - 0.45) / 0.55;
            (0.972 + 0.014 * (u * 7. + k * 5.).sin().abs(), top + 0.004 - 0.27 * k)
        };
        v(x, y, -0.20 + (u - 0.5) * 0.32 + 0.02 * (t * 5.).sin())
    });
    stockpot(m, v(-0.45, 0.216, 0.), 0.19, 0.26, true);
    stockpot(m, v(0.06, 0.216, 0.02), 0.15, 0.20, false);
    m.block(OAK, v(0.52, 0.34, 0.), v(0.44, 0.24, 0.40), 0.008);
}
/// Crates tipped out for the cooks.
fn greens(m: &mut Model, top: f32, rng: &mut Random) {
    let leaf = food(0x5f7f38, 72);
    // Crate of tomatoes on the west end, leaving the east end clear for hot sauce service.
    m.apply(v(-0.66, top, -0.04), yaw(0.12), |m| {
        let f = food(0xb3331f, 34);
        for z in [-0.17, 0.17] {
            for y in [0.035, 0.095] {
                m.block(OAK, v(0., y, z), v(0.46, 0.05, 0.012), 0.003);
            }
        }
        for x in [-0.225, 0.225] {
            m.block(OAK, v(x, 0.07, 0.), v(0.014, 0.14, 0.34), 0.003);
        }
        m.block(OAK, v(0., 0.012, 0.), v(0.44, 0.012, 0.33), 0.002);
        for k in 0..26 {
            let layer = (k / 13) as f32;
            let p = v(
                -0.17 + 0.085 * (k % 5) as f32 + rng.span(-0.01, 0.01),
                0.055 + 0.05 * layer,
                -0.11 + 0.10 * ((k % 13) / 5) as f32 + rng.span(-0.01, 0.01),
            );
            m.oval(f, p, V::splat(rng.span(0.034, 0.042)) * v(1., 0.88, 1.), 11);
        }
    });
    // Cabbages, a colander of beans, leeks and the knife that trims them.
    for (x, z, r) in [
        (-0.22, -0.18, 0.085),
        (-0.06, -0.24, 0.075),
        (-0.15, -0.05, 0.080),
    ] {
        for layer in 0..3 {
            let k = 1. - 0.10 * layer as f32;
            m.grid(leaf, 26, 10, true, |u, t| {
                let a = PI * (t - 0.5);
                let frill = 1. + 0.07 * (u * TAU * (5. + layer as f32) + t * 9.).sin();
                v(x, top + r * 0.9, z)
                    + (radial(u * TAU) * a.cos() + V::Y * a.sin()) * r * k * frill
            });
        }
    }
    let c = v(0.24, top, -0.20);
    m.turn(
        TIN,
        c,
        26,
        &[
            (0.05, 0.),
            (0.055, 0.012),
            (0.11, 0.045),
            (0.135, 0.10),
            (0.142, 0.104),
            (0.13, 0.098),
            (0.10, 0.05),
            (0., 0.03),
        ],
    );
    for _ in 0..60 {
        let a =
            radial(rng.span(0., TAU)) * 0.10 * rng.unit().sqrt() + c + V::Y * rng.span(0.06, 0.10);
        let d = radial(rng.span(0., TAU)) * 0.03;
        m.rod(food(0x4f7a2e, 58), a - d, a + d, 0.004, 0.003, 5);
    }
    m.block(
        DARK_OAK,
        v(0.12, top + 0.012, 0.16),
        v(0.50, 0.024, 0.28),
        0.006,
    );
    for i in 0..5 {
        let a = v(-0.08, top + 0.038, 0.08 + 0.036 * i as f32);
        m.rod(food(0xdfe3c4, 40), a, a + V::X * 0.18, 0.015, 0.016, 10);
        m.rod(
            leaf,
            a + V::X * 0.18,
            a + v(0.36, 0.01, 0.01),
            0.016,
            0.028,
            8,
        );
    }
    m.block(
        STEEL,
        v(0.02, top + 0.028, 0.28),
        v(0.22, 0.003, 0.036),
        0.001,
    );
    m.block(
        DARK_OAK,
        v(-0.15, top + 0.032, 0.28),
        v(0.12, 0.018, 0.024),
        0.005,
    );
    // Wide steaming copper braiser on an iron trivet, water pitcher and crumpled dish cloth.
    let jus = surface("wax", 0x5c2610, 12, 0);
    m.ring(IRON, v(0.56, top + 0.008, -0.02), 0.155, 0.008, 20);
    stockpot(m, v(0.56, top + 0.015, -0.02), 0.165, 0.12, false);
    m.disc(jus, v(0.56, top + 0.115, -0.02), 0.155, 0.006, 20);
    m.rod(OAK, v(0.55, top + 0.09, -0.02), v(0.72, top + 0.23, 0.10), 0.007, 0.006, 7);
    // Stainless water pitcher on the front-west oak prep planks.
    m.turn(
        TIN,
        v(-0.56, top, 0.26),
        22,
        &[
            (0., 0.006),
            (0.062, 0.),
            (0.072, 0.06),
            (0.056, 0.16),
            (0.064, 0.21),
            (0.058, 0.21),
            (0., 0.16),
        ],
    );
    m.arc(
        TIN,
        [
            v(-0.62, top + 0.19, 0.26),
            v(-0.68, top + 0.16, 0.26),
            v(-0.68, top + 0.07, 0.26),
            v(-0.63, top + 0.05, 0.26),
        ],
        0.007,
        0.007,
        10,
    );
    // Crumpled striped chef's cloth hanging cleanly outside the 0.94 m oak table edge.
    m.grid(STRIPE, 10, 12, false, |u, t| {
        let (x, y) = if t < 0.44 {
            let k = t / 0.44;
            (0.72 + 0.25 * k, top + 0.008 + 0.011 * (u * 9. + k * 4.).sin().abs())
        } else {
            let k = (t - 0.44) / 0.56;
            (0.972 + 0.014 * (u * 8. + k * 5.).sin().abs(), top + 0.004 - 0.25 * k)
        };
        v(x, y, 0.16 + (u - 0.5) * 0.28 + 0.02 * (t * 6.).sin())
    });
    stockpot(m, v(0.42, 0.216, 0.), 0.20, 0.30, true);
    stockpot(m, v(-0.08, 0.216, 0.02), 0.17, 0.22, true);
    m.turn(
        TIN,
        v(-0.52, 0.216, 0.),
        24,
        &[
            (0., 0.01),
            (0.13, 0.),
            (0.17, 0.24),
            (0.178, 0.245),
            (0.16, 0.23),
            (0., 0.03),
        ],
    );
}

fn tyre(m: &mut Model, c: V, turn: f32) {
    m.apply(c, yaw(turn), |m| {
        m.turn(
            RUBBER,
            V::ZERO,
            40,
            &[
                (0.205, -0.06),
                (0.24, -0.095),
                (0.30, -0.098),
                (0.325, -0.075),
                (0.332, 0.),
                (0.325, 0.075),
                (0.30, 0.098),
                (0.24, 0.095),
                (0.205, 0.06),
                (0.205, -0.06),
            ],
        );
        for i in 0..40 {
            let a = i as f32 * TAU / 40.;
            for s in [-1., 1.] {
                m.apply(radial(a) * 0.327 + V::Y * 0.045 * s, yaw(a), |m| {
                    m.block(RUBBER, V::ZERO, v(0.026, 0.052, 0.016), 0.003)
                });
            }
        }
    });
}
fn can(m: &mut Model, f: Finish, c: V, turn: f32, size: V) {
    m.apply(c, yaw(turn), |m| {
        m.block(f, V::Y * size.y * 0.5, size, 0.012);
        m.block(
            CREAM,
            v(0., size.y * 0.5, size.z * 0.5),
            v(size.x * 0.72, size.y * 0.42, 0.003),
            0.001,
        );
        // Subtle printed band and lettering bars on each tin label.
        m.block(
            PRINT,
            v(0., size.y * 0.58, size.z * 0.5 + 0.002),
            v(size.x * 0.54, size.y * 0.06, 0.0008),
            0.,
        );
        m.block(
            PRINT,
            v(0., size.y * 0.46, size.z * 0.5 + 0.002),
            v(size.x * 0.42, size.y * 0.035, 0.0008),
            0.,
        );
        m.arc(
            IRON,
            [
                v(-0.05, size.y, 0.),
                v(-0.05, size.y + 0.05, 0.),
                v(0.05, size.y + 0.05, 0.),
                v(0.05, size.y, 0.),
            ],
            0.005,
            0.005,
            8,
        );
        m.rod(
            BRONZE,
            v(size.x * 0.36, size.y, 0.),
            v(size.x * 0.36, size.y + 0.035, 0.),
            0.014,
            0.014,
            10,
        );
    });
}

fn motor_court(m: &mut Model) {
    let mut rng = Random::new(4102);
    // Workbench under a board where every tool has a painted outline.
    m.apply(v(0., 0., 16.83), yaw(PI), |m| {
        solid(m, v(0., 0.45, 0.32), v(2.5, 0.9, 0.62));
        for i in 0..4 {
            m.block(
                OAK,
                v(0., 0.87, 0.10 + i as f32 * 0.148),
                v(2.5 - 0.03 * (i % 2) as f32, 0.055, 0.143),
                0.008,
            );
        }
        for x in [-1.15, 1.15] {
            for z in [0.08, 0.56] {
                m.block(DARK_OAK, v(x, 0.42, z), v(0.09, 0.84, 0.09), 0.008);
            }
        }
        m.block(OAK, v(0., 0.24, 0.32), v(2.36, 0.035, 0.52), 0.006);
        m.block(DARK_OAK, v(0.62, 0.74, 0.50), v(0.62, 0.17, 0.10), 0.008);
        m.oval(BRONZE, v(0.62, 0.74, 0.565), v(0.020, 0.020, 0.020), 10);
        // Framed workshop pegboard in muted weathered board timber so hung steel tools
        // read as tools, never as glowing letters on a white signboard.
        let pegboard = surface("oak", 0x9b8668, 76, 0);
        m.block(pegboard, v(0., 1.70, 0.018), v(2.3, 0.72, 0.020), 0.004);
        m.apply(v(0., 1.70, 0.016), Quat::IDENTITY, |m| {
            surround(m, DARK_OAK, 2.30, 0.72, 0.034, 0.024)
        });
        // Horizontal wooden tool cleat and peg rail across the upper board.
        m.block(DARK_OAK, v(0., 1.94, 0.032), v(2.24, 0.032, 0.016), 0.003);
        // Jars of screws on a shelf under the tools.
        m.block(OAK, v(0., 1.36, 0.075), v(2.3, 0.022, 0.13), 0.004);
        for i in 0..14 {
            let c = v(
                -1.02 + 0.157 * i as f32 + rng.span(-0.02, 0.02),
                1.371,
                0.08,
            );
            let h = rng.span(0.05, 0.085);
            let fill = [BRONZE, TOOL_STEEL, HIDE][i % 3];
            m.turn(
                fill,
                c,
                12,
                &[(0., 0.), (0.027, 0.), (0.027, h * 0.7), (0., h * 0.7)],
            );
            m.turn(GLASS, c, 14, &[(0.030, 0.), (0.031, h)]);
            m.disc(
                [RED, TIN, CREAM][i % 3],
                c + V::Y * (h + 0.006),
                0.031,
                0.014,
                14,
            );
        }
        // Recognizable garage tools in oiled brushed steel: open-end spanners with U-jaws,
        // claw hammers, screwdrivers, pliers and a hand saw on the right end.
        let spanner = |m: &mut Model, f: Finish, x: f32, top: f32, z: f32, long: f32, thick: f32| {
            m.apply(v(x, top - long * 0.5, z), Quat::from_rotation_z(0.04), |m| {
                m.block(f, V::ZERO, v(0.016, long, thick), 0.002);
                for (sy, scale) in [(1., 1.0), (-1., 0.84)] {
                    let head = v(0., sy * long * 0.5, 0.);
                    m.apply(head, Quat::from_rotation_z(sy * 0.32), |m| {
                        m.block(f, v(0., -sy * 0.008 * scale, 0.), v(0.044 * scale, 0.018 * scale, thick), 0.002);
                        for sx in [-1., 1.] {
                            m.block(
                                f,
                                v(sx * 0.016 * scale, sy * 0.014 * scale, 0.),
                                v(0.011 * scale, 0.034 * scale, thick),
                                0.002,
                            );
                        }
                    });
                }
            });
        };
        for i in 0..10 {
            let x = -1.00 + i as f32 * 0.195;
            let top = 1.94 - 0.015 * (i % 3) as f32;
            m.rod(
                IRON,
                v(x, top, 0.025),
                v(x, top + 0.010, 0.062),
                0.004,
                0.004,
                6,
            );
            let missing = i == 6;
            let f = if missing { SLATE } else { TOOL_STEEL };
            let z = if missing { 0.0295 } else { 0.048 };
            let thick = if missing { 0.0012 } else { 0.009 };
            match i {
                0 | 3 | 6 => {
                    // Open-end spanners of graduated size (slot 6 is the missing painted outline).
                    let long = 0.21 + 0.028 * (i / 3) as f32;
                    spanner(m, f, x, top - 0.02, z, long, thick);
                }
                1 | 7 => {
                    // Claw hammer with curved prongs and tapered hardwood handle.
                    m.rod(OAK, v(x, top - 0.02, z), v(x, top - 0.34, z), 0.011, 0.015, 8);
                    m.block(IRON, v(x - 0.015, top - 0.02, z), v(0.072, 0.030, 0.028), 0.005);
                    m.apply(v(x - 0.056, top - 0.02, z), Quat::from_rotation_z(HALF_PI), |m| {
                        m.disc(TOOL_STEEL, V::ZERO, 0.015, 0.014, 10)
                    });
                    m.arc(
                        IRON,
                        [
                            v(x + 0.015, top - 0.012, z),
                            v(x + 0.046, top - 0.018, z),
                            v(x + 0.064, top - 0.048, z),
                            v(x + 0.068, top - 0.074, z),
                        ],
                        0.011,
                        0.004,
                        8,
                    );
                }
                2 | 5 | 8 => {
                    // Screwdrivers with turned red/hide grips, brass ferrules and slim shafts.
                    let grip = if i == 5 { HIDE } else { RED };
                    let long = 0.14 + 0.035 * (i % 3) as f32;
                    m.rod(grip, v(x, top, z), v(x, top - 0.095, z), 0.014, 0.011, 9);
                    m.disc(BRONZE, v(x, top - 0.098, z), 0.010, 0.014, 8);
                    m.rod(TOOL_STEEL, v(x, top - 0.10, z), v(x, top - 0.10 - long, z), 0.0035, 0.0035, 6);
                }
                4 => {
                    // Pliers: crossed pivot with dipped handles and pinched jaws.
                    for s in [-1., 1.] {
                        m.rod(
                            RED,
                            v(x + s * 0.006, top - 0.07, z),
                            v(x + s * 0.038, top - 0.24, z),
                            0.009,
                            0.008,
                            7,
                        );
                        m.rod(
                            TOOL_STEEL,
                            v(x + s * 0.006, top - 0.07, z),
                            v(x + s * 0.010, top - 0.01, z),
                            0.007,
                            0.004,
                            7,
                        );
                    }
                    m.oval(IRON, v(x, top - 0.07, z + 0.004), V::splat(0.012), 8);
                }
                _ => {
                    // Hand saw hanging vertically at the right end of the board.
                    m.apply(v(x + 0.06, top - 0.04, z), Quat::from_rotation_z(-0.08), |m| {
                        m.block(DARK_OAK, v(0., 0., 0.), v(0.11, 0.085, 0.020), 0.008);
                        m.grid(TOOL_STEEL, 1, 1, false, |u, t| {
                            let w = mix(0.11, 0.045, t);
                            v((u - 0.5) * w, -0.04 - 0.36 * t, 0.)
                        });
                    });
                }
            }
        }
        // Cast-iron vice with connected lead screw, oil cans, crumpled rag and tomorrow's paper.
        let vice = surface("enamel", 0x35444d, 40, 32);
        m.block(vice, v(-0.92, 0.95, 0.50), v(0.13, 0.11, 0.17), 0.010);
        for z in [0.56, 0.63] {
            m.block(vice, v(-0.92, 1.02, z), v(0.15, 0.055, 0.032), 0.006);
        }
        m.rod(TOOL_STEEL, v(-0.92, 0.95, 0.50), v(-0.92, 0.95, 0.705), 0.011, 0.011, 8);
        m.oval(IRON, v(-0.92, 0.95, 0.70), V::splat(0.019), 10);
        m.rod(
            TOOL_STEEL,
            v(-1.03, 0.95, 0.70),
            v(-0.81, 0.95, 0.70),
            0.006,
            0.006,
            7,
        );
        for sx in [-1.03, -0.81] {
            m.oval(IRON, v(sx, 0.95, 0.70), V::splat(0.010), 8);
        }
        can(m, RED, v(-0.46, 0.90, 0.20), 0.3, v(0.15, 0.20, 0.08));
        can(m, TIN, v(-0.27, 0.90, 0.17), -0.4, v(0.12, 0.15, 0.07));
        // Softly crumpled oil-stained workshop rag rather than a regular corrugated sine grid.
        let rag = surface("linen", 0xb8af9c, 88, 0);
        m.grid(rag, 14, 14, false, |u, t| {
            let (du, dt) = (u - 0.5, t - 0.5);
            let r2 = du * du + dt * dt;
            let pouch = 0.034 * (-r2 * 10.).exp();
            let crease = 0.010 * (u * 5.3 + t * 2.1).sin() * (1. - r2 * 2.2).max(0.);
            let warp = 0.04 * (t * 4.2 + 0.7).sin();
            v(
                0.05 + 0.25 * du + warp * (0.5 - dt.abs()),
                0.902 + (pouch + crease).max(0.),
                0.35 - 0.20 * dt + 0.03 * (u * 3.7).cos(),
            )
        });
        page(m, v(0.52, 0.90, 0.36), 0.30, 0.40, 0.34, 14);
        m.turn(
            CREAM,
            v(0.95, 0.90, 0.24),
            18,
            &[
                (0., 0.),
                (0.03, 0.),
                (0.038, 0.07),
                (0.041, 0.09),
                (0.036, 0.085),
                (0.03, 0.012),
                (0., 0.012),
            ],
        );
        m.disc(HIDE, v(0.95, 0.968, 0.24), 0.034, 0.002, 16);
        for _ in 0..9 {
            let x = rng.span(-0.22, 0.30);
            let c = v(x, 0.904, rng.span(0.28, 0.56));
            m.disc(BRONZE, c, 0.007, 0.007, 6);
        }
        let olive_tin = surface("enamel", 0x3b4a42, 38, 22);
        for i in 0..3 {
            can(
                m,
                [CREAM, RED, olive_tin][i],
                v(-0.9 + i as f32 * 0.32, 0.26, 0.30),
                0.2 * i as f32,
                v(0.17, 0.25, 0.11),
            );
        }
        m.block(OAK, v(0.6, 0.36, 0.30), v(0.50, 0.20, 0.32), 0.008);
    });
    // Spare tyres beside the workbench, clear of Pier 3 at x = -3.10.
    let c = v(-2.25, 0.10, 16.42);
    solid(m, c + V::Y * 0.20, v(0.7, 0.62, 0.7));
    for i in 0..3 {
        tyre(
            m,
            c + v(0.02 * i as f32, 0.197 * i as f32, 0.015 * i as f32),
            i as f32,
        );
    }
    m.apply(
        c + v(0.62, 0.225, -0.05),
        Quat::from_rotation_z(1.36),
        |m| tyre(m, V::ZERO, 0.),
    );
    // Oil drum with a pump clear of Pier 4 at x = 3.10, jack, and a bucket still full of suds.
    let c = v(2.28, 0., 16.44);
    solid(m, c + V::Y * 0.44, v(0.6, 0.88, 0.6));
    m.turn(
        surface("enamel", 0x23404a, 47, 22),
        c,
        36,
        &[
            (0., 0.01),
            (0.285, 0.),
            (0.29, 0.012),
            (0.285, 0.28),
            (0.296, 0.295),
            (0.285, 0.31),
            (0.285, 0.57),
            (0.296, 0.585),
            (0.285, 0.60),
            (0.285, 0.86),
            (0.292, 0.875),
            (0.275, 0.875),
            (0.27, 0.86),
            (0., 0.86),
        ],
    );
    m.rod(
        BRONZE,
        c + v(0.12, 0.86, 0.),
        c + v(0.12, 1.24, 0.),
        0.018,
        0.018,
        10,
    );
    m.arc(
        BRONZE,
        [
            c + v(0.12, 1.2, 0.),
            c + v(0.02, 1.34, 0.),
            c + v(-0.12, 1.30, -0.1),
            c + v(-0.16, 1.05, -0.14),
        ],
        0.011,
        0.009,
        10,
    );
    m.apply(v(8.55, 0., 14.9), yaw(0.6), |m| {
        m.block(RED, v(0., 0.09, 0.), v(0.20, 0.10, 0.52), 0.016);
        m.rod(IRON, v(0., 0.13, 0.2), v(0., 0.72, 0.62), 0.013, 0.013, 9);
        for (x, z) in [(-0.11, 0.2), (0.11, 0.2), (-0.11, -0.2), (0.11, -0.2)] {
            m.apply(v(x, 0.045, z), Quat::from_rotation_z(HALF_PI), |m| {
                m.disc(IRON, V::ZERO, 0.045, 0.03, 16)
            });
        }
    });
    let c = v(3.55, 0., 12.2);
    m.turn(
        TIN,
        c,
        24,
        &[
            (0., 0.01),
            (0.10, 0.),
            (0.145, 0.26),
            (0.15, 0.262),
            (0.138, 0.25),
            (0.13, 0.20),
            (0., 0.20),
        ],
    );
    m.arc(
        IRON,
        [
            c + v(-0.145, 0.25, 0.),
            c + v(-0.15, 0.40, 0.1),
            c + v(0.15, 0.40, 0.1),
            c + v(0.145, 0.25, 0.),
        ],
        0.004,
        0.004,
        14,
    );
    let froth = surface("wax", 0xd3d6d0, 62, 0);
    m.grid(froth, 40, 12, true, |u, t| {
        let r = 0.134 * t;
        let p = radial(-u * TAU) * r;
        let lumps = (p.x * 61. + 1.3 * (p.z * 47.).sin()).sin() * (p.z * 71.).cos();
        let fine = (p.x * 173.).sin() * (p.z * 191. + p.x * 60.).sin();
        c + p + V::Y * (0.222 + 0.012 * lumps + 0.004 * fine - 0.030 * t * t * t)
    });
    // It has slopped over one side and run down.
    for i in 0..9 {
        let p = c + radial(0.9 + 0.09 * i as f32) * 0.152 + V::Y * (0.245 - 0.004 * (i * i) as f32);
        m.oval(froth, p, v(0.012, rng.span(0.008, 0.022), 0.012), 8);
    }
    m.oval(
        surface("wax", 0xcf9a4c, 91, 0),
        c + v(0.22, 0.03, 0.09),
        v(0.07, 0.03, 0.05),
        12,
    );

    // Steel corners on the piers between the bays, each of them hit at least once.
    let paint = surface("enamel", 0xc79a2c, 55, 6);
    for x in PIERS {
        m.apply(v(x, 0., 16.84), yaw(PI), |m| {
            solid(m, v(0., 2.45, 0.10), v(0.52, 4.9, 0.22));
            for s in [-1., 1.] {
                for k in 0..6 {
                    let f = if k % 2 == 0 { paint } else { IRON };
                    let c = v(0.235 * s, 0.30 + 0.16 * k as f32, 0.203);
                    let nudge = rng.span(-0.003, 0.003);
                    m.block(f, c + V::Z * nudge, v(0.075, 0.158, 0.012), 0.003);
                    m.block(
                        f,
                        v(0.254 * s + nudge, c.y, 0.165),
                        v(0.012, 0.158, 0.075),
                        0.003,
                    );
                }
                for y in [0.30, 1.10] {
                    m.oval(IRON, v(0.235 * s, y, 0.212), v(0.010, 0.010, 0.006), 8);
                }
            }
        });
    }
    // A slotted gutter takes the washing water to one drain.
    for i in 0..46 {
        let x = -22.6 + i as f32;
        for s in [-1., 1.] {
            m.block(
                IRON,
                v(x, 0.004, 10.62 + 0.085 * s),
                v(0.992, 0.012, 0.022),
                0.003,
            );
        }
        if (i as i32 - 23).abs() < 13 {
            for k in 0..12 {
                m.block(
                    IRON,
                    v(x - 0.46 + 0.083 * k as f32, 0.003, 10.62),
                    v(0.030, 0.010, 0.155),
                    0.002,
                );
            }
        }
    }
    m.block(PATENT, v(0., 0.0015, 10.62), v(45.6, 0.003, 0.150), 0.);
    // Extinguishers, a clock and the breaker box with its door ajar.
    for x in [-6.2, 12.4] {
        let c = v(x, 0.92, 16.68);
        m.turn(
            RED,
            c,
            20,
            &[
                (0., 0.),
                (0.062, 0.004),
                (0.068, 0.03),
                (0.068, 0.36),
                (0.052, 0.42),
                (0.020, 0.45),
                (0.018, 0.50),
                (0., 0.50),
            ],
        );
        m.arc(
            RUBBER,
            [
                c + v(0.01, 0.48, 0.),
                c + v(0.13, 0.52, -0.02),
                c + v(0.12, 0.2, -0.04),
                c + v(0.08, 0.10, -0.05),
            ],
            0.008,
            0.009,
            14,
        );
        m.block(IRON, c + v(0., 0.505, -0.02), v(0.022, 0.018, 0.10), 0.004);
        m.block(CREAM, c + v(0., 0.22, -0.067), v(0.07, 0.10, 0.004), 0.002);
        // Wall mounting bracket and retaining strap anchoring the extinguisher to the brick wall.
        m.block(IRON, c + v(0., 0.26, 0.142), v(0.045, 0.34, 0.014), 0.003);
        m.block(IRON, c + v(0., 0.40, 0.085), v(0.036, 0.020, 0.125), 0.003);
        m.block(IRON, c + v(0., 0.14, 0.105), v(0.036, 0.022, 0.085), 0.003);
        m.ring(IRON, c + v(0., 0.14, 0.), 0.071, 0.008, 20);
        // Brass-framed vintage enamel fire-point plaque with crisp pictogram border.
        m.apply(c + v(0., 0.88, 0.142), yaw(PI), |m| {
            m.block(RED, v(0., 0., 0.006), v(0.26, 0.30, 0.010), 0.003);
            surround(m, BRONZE, 0.26, 0.30, 0.014, 0.016);
            surround(m, CREAM, 0.22, 0.26, 0.007, 0.013);
            // Bold top and bottom title bars plus sculpted white extinguisher silhouette.
            m.block(CREAM, v(0., 0.095, 0.0125), v(0.16, 0.020, 0.002), 0.);
            m.block(CREAM, v(0., -0.102, 0.0125), v(0.13, 0.012, 0.002), 0.);
            m.block(CREAM, v(-0.016, -0.012, 0.0125), v(0.052, 0.115, 0.002), 0.004);
            m.block(CREAM, v(-0.016, 0.056, 0.0125), v(0.020, 0.022, 0.002), 0.002);
            m.block(CREAM, v(-0.004, 0.066, 0.0125), v(0.046, 0.009, 0.002), 0.);
            m.arc(
                CREAM,
                [
                    v(-0.002, 0.056, 0.0125),
                    v(0.042, 0.050, 0.0125),
                    v(0.048, -0.012, 0.0125),
                    v(0.036, -0.048, 0.0125),
                ],
                0.0055,
                0.007,
                10,
            );
        });
    }
    m.apply(v(0., 3.05, 16.83), yaw(PI), |m| dial(m, 0.27));
    m.apply(v(6.85, 1.5, 16.83), yaw(PI), |m| {
        let grey = surface("enamel", 0x5d6a68, 48, 20);
        let warn = surface("enamel", 0xc79a2c, 55, 6);
        m.block(grey, v(0., 0., 0.07), v(0.52, 0.72, 0.14), 0.012);
        m.apply(v(-0.26, 0., 0.142), yaw(-0.9), |m| {
            m.block(grey, v(0.26, 0., 0.), v(0.52, 0.72, 0.012), 0.005);
            // Yellow high-voltage diamond warning placard on the outer breaker door.
            m.apply(v(0.26, 0.06, 0.008), Quat::from_rotation_z(HALF_PI * 0.5), |m| {
                m.block(warn, V::ZERO, v(0.11, 0.11, 0.003), 0.001);
                surround(m, IRON, 0.11, 0.11, 0.008, 0.004);
            });
            m.rod(IRON, v(0.272, 0.105, 0.010), v(0.246, 0.062, 0.010), 0.005, 0.005, 6);
            m.rod(IRON, v(0.246, 0.062, 0.010), v(0.276, 0.062, 0.010), 0.005, 0.005, 6);
            m.rod(IRON, v(0.276, 0.062, 0.010), v(0.248, 0.016, 0.010), 0.005, 0.003, 6);
        });
        for i in 0..10 {
            let c = v(
                -0.12 + 0.24 * (i % 2) as f32,
                0.24 - 0.11 * (i / 2) as f32,
                0.146,
            );
            m.block(PATENT, c, v(0.10, 0.075, 0.018), 0.004);
            m.block(
                CREAM,
                c + v(0.012 * (i % 3) as f32, 0., 0.014),
                v(0.018, 0.034, 0.018),
                0.004,
            );
        }
        for x in [-0.14, 0., 0.14] {
            m.rod(TIN, v(x, 0.36, 0.06), v(x, 3.72, 0.06), 0.013, 0.013, 9);
        }
    });

    // Dark-oak framed garage cork noticeboards instead of bare scraps pasted onto plaster.
    let cork = surface("oak", 0x9b8668, 76, 0);
    for (x, seed) in [(4.7, 71), (-7.15, 29), (13.6, 53)] {
        m.apply(v(x, 1.95, 16.835), yaw(PI), |m| {
            m.block(cork, v(0., 0., 0.010), v(1.06, 0.76, 0.014), 0.003);
            surround(m, DARK_OAK, 1.06, 0.76, 0.032, 0.024);
            m.apply(V::Z * 0.017, Quat::IDENTITY, |m| notices(m, 0.96, 0.66, seed));
        });
    }

    // Keys behind the desk, mounted cleanly above the 1.56 m bottle-glaze dado rail.
    m.apply(v(5.14, 0., 9.17), Quat::IDENTITY, |m| {
        m.block(
            surface("velvet", 0x3f5a48, 88, 0),
            v(0., 1.98, 0.016),
            v(1.06, 0.66, 0.030),
            0.006,
        );
        m.apply(v(0., 1.98, 0.022), Quat::IDENTITY, |m| {
            surround(m, OAK, 1.06, 0.66, 0.040, 0.026)
        });
        for i in 0..24 {
            let p = v(
                -0.44 + (i % 8) as f32 * 0.125,
                2.20 - (i / 8) as f32 * 0.20,
                0.032,
            );
            m.rod(BRONZE, p, p + v(0., 0.008, 0.024), 0.003, 0.004, 6);
            m.block(
                CREAM,
                p + v(0., 0.045, 0.001),
                v(0.034, 0.018, 0.002),
                0.001,
            );
            if i % 7 == 3 || i == 12 {
                continue;
            }
            let swing = Quat::from_rotation_z(rng.span(-0.16, 0.16));
            m.apply(p + v(0., 0., 0.018), swing, |m| {
                m.block(STEEL, v(0.004, -0.040, 0.), v(0.009, 0.055, 0.003), 0.001);
                m.block(
                    HIDE,
                    v(-0.004, -0.062, 0.005),
                    v(0.026, 0.055, 0.004),
                    0.002,
                );
            });
        }
        // The valet's stand, with the ledger open, brass front trim, and a banker's lamp.
        solid(m, v(0., 0.55, 0.42), v(0.62, 1.1, 0.42));
        m.block(DARK_OAK, v(0., 0.52, 0.42), v(0.58, 1.02, 0.38), 0.010);
        m.apply(v(0., 0.54, 0.614), Quat::IDENTITY, |m| {
            surround(m, BRONZE, 0.44, 0.68, 0.014, 0.008)
        });
        m.block(OAK, v(0., 0.05, 0.42), v(0.64, 0.10, 0.44), 0.010);
        // Slatted oak duckboard mat keeping the valet's shoes off the wet cobbles.
        for i in 0..7 {
            m.block(
                OAK,
                v(0., 0.022, 0.72 + i as f32 * 0.065),
                v(0.76, 0.016, 0.048),
                0.003,
            );
        }
        for sx in [-0.30, 0.30] {
            m.block(DARK_OAK, v(sx, 0.008, 0.915), v(0.045, 0.016, 0.44), 0.002);
        }
        // Classic brass and emerald-glass Art Deco banker's desk lamp on the podium.
        let shade_green = surface("enamel", 0x1c6943, 20, 12);
        let bulb_warm = surface("linen", 0xffe4aa, 55, 0).lit(12);
        m.turn(
            BRONZE,
            v(-0.22, 1.10, 0.25),
            18,
            &[(0.062, 0.), (0.060, 0.014), (0.022, 0.032), (0.012, 0.045), (0., 0.045)],
        );
        m.arc(
            GOLD,
            [
                v(-0.22, 1.14, 0.25),
                v(-0.23, 1.30, 0.24),
                v(-0.20, 1.37, 0.32),
                v(-0.16, 1.34, 0.36),
            ],
            0.007,
            0.006,
            10,
        );
        m.apply(v(-0.16, 1.34, 0.36), Quat::from_rotation_x(0.32) * yaw(-0.28), |m| {
            m.block(shade_green, v(0., 0.02, 0.), v(0.18, 0.055, 0.095), 0.022);
            m.oval(bulb_warm, v(0., -0.010, 0.005), v(0.058, 0.018, 0.026), 10);
        });
        m.apply(v(0., 1.08, 0.42), Quat::from_rotation_x(-0.22), |m| {
            m.block(DARK_OAK, V::ZERO, v(0.68, 0.030, 0.46), 0.008);
            m.block(HIDE, v(-0.06, 0.021, -0.01), v(0.42, 0.014, 0.29), 0.004);
            for s in [-1., 1.] {
                page(m, v(-0.06 + s * 0.098, 0.030, -0.01), 0.19, 0.26, PI, 11);
            }
            m.rod(
                PATENT,
                v(0.20, 0.024, 0.08),
                v(0.26, 0.024, -0.06),
                0.005,
                0.003,
                7,
            );
        });
        m.turn(
            BRONZE,
            v(0.24, 1.12, 0.28),
            18,
            &[
                (0.045, 0.),
                (0.045, 0.006),
                (0.036, 0.028),
                (0.012, 0.042),
                (0., 0.044),
            ],
        );
    });
    // Valet apron service crate, chamois cloth and radiator watering can along the
    // north brick wall (x = 3.7..4.5, clear of the partition and the z = 10.62 drain).
    m.apply(v(3.84, 0., 9.56), yaw(0.08), |m| {
        solid(m, v(0., 0.18, 0.), v(0.62, 0.36, 0.42));
        for z in [-0.19, 0.19] {
            for y in [0.06, 0.18, 0.30] {
                m.block(OAK, v(0., y, z), v(0.60, 0.095, 0.018), 0.004);
            }
        }
        for x in [-0.29, 0.29] {
            m.block(DARK_OAK, v(x, 0.18, 0.), v(0.022, 0.35, 0.39), 0.004);
        }
        m.block(OAK, v(0., 0.014, 0.), v(0.58, 0.022, 0.38), 0.003);
        can(m, RED, v(-0.15, 0.026, -0.02), 0.22, v(0.15, 0.24, 0.09));
        can(m, CREAM, v(0.03, 0.026, 0.03), -0.18, v(0.14, 0.22, 0.09));
        // Tall brass pouring funnel tucked beside the oil tins.
        m.turn(
            BRONZE,
            v(0.19, 0.026, -0.04),
            20,
            &[(0.012, 0.), (0.015, 0.12), (0.072, 0.26), (0.076, 0.27), (0.068, 0.27), (0.012, 0.12)],
        );
        // Yellow chamois cloth draped cleanly outside the crate's 0.20 m front slat.
        let chamois = surface("linen", 0xcfa44e, 86, 0);
        m.grid(chamois, 10, 12, false, |u, t| {
            let (s, y, z) = if t < 0.35 {
                let k = t / 0.35;
                (u - 0.5, 0.362 + 0.012 * (k * PI).sin(), 0.06 + 0.162 * k)
            } else {
                let k = (t - 0.35) / 0.65;
                (u - 0.5, 0.362 - 0.26 * k, 0.222 + 0.014 * (u * 7. + k * 4.).sin().abs())
            };
            v(0.11 + s * 0.22 + 0.02 * (t * 5.).sin(), y, z)
        });
    });
    // Galvanized garage radiator watering can beside the service crate.
    m.apply(v(4.46, 0., 9.66), yaw(-0.55), |m| {
        m.turn(
            TIN,
            V::ZERO,
            24,
            &[
                (0., 0.008),
                (0.115, 0.),
                (0.12, 0.015),
                (0.118, 0.29),
                (0.11, 0.30),
                (0.065, 0.30),
                (0.065, 0.28),
                (0., 0.28),
            ],
        );
        m.rod(TIN, v(0.10, 0.07, 0.), v(0.34, 0.31, 0.), 0.024, 0.011, 10);
        m.disc(BRONZE, v(0.35, 0.32, 0.), 0.024, 0.018, 12);
        m.arc(
            TIN,
            [v(-0.11, 0.26, 0.), v(-0.20, 0.28, 0.), v(-0.20, 0.08, 0.), v(-0.11, 0.08, 0.)],
            0.009,
            0.009,
            12,
        );
        m.arc(
            TIN,
            [v(-0.10, 0.29, 0.), v(-0.04, 0.41, 0.), v(0.08, 0.41, 0.), v(0.11, 0.29, 0.)],
            0.009,
            0.009,
            12,
        );
    });
    // Red sand buckets and a coiled hose on the brick.
    for (i, x) in [-10.3, -8.35, 10.2].into_iter().enumerate() {
        let c = v(x, 1.72, 16.70);
        if i == 1 {
            // Wall-mounted iron hose saddle anchoring the coiled rubber hose to the brick wall.
            m.block(IRON, c + v(0., 0.16, 0.125), v(0.14, 0.18, 0.016), 0.003);
            m.block(IRON, c + v(0., 0.19, 0.035), v(0.10, 0.024, 0.175), 0.004);
            for k in 0..5 {
                m.apply(
                    c + V::Z * (0.03 - 0.028 * k as f32),
                    Quat::from_rotation_x(HALF_PI),
                    |m| m.ring(RUBBER, V::ZERO, 0.21 + 0.006 * (k % 2) as f32, 0.015, 36),
                );
            }
            m.rod(
                BRONZE,
                c + v(0.16, -0.16, -0.05),
                c + v(0.20, -0.52, -0.05),
                0.014,
                0.019,
                10,
            );
        } else {
            m.turn(
                RED,
                c - V::Y * 0.30,
                22,
                &[
                    (0., 0.),
                    (0.085, 0.),
                    (0.125, 0.24),
                    (0.13, 0.245),
                    (0.118, 0.23),
                    (0., 0.21),
                ],
            );
            m.arc(
                IRON,
                [
                    c + v(-0.12, -0.06, 0.),
                    c + v(-0.1, 0.14, 0.),
                    c + v(0.1, 0.14, 0.),
                    c + v(0.12, -0.06, 0.),
                ],
                0.004,
                0.004,
                14,
            );
            m.rod(
                IRON,
                c + v(0., 0.09, 0.13),
                c + v(0., 0.09, -0.02),
                0.007,
                0.007,
                7,
            );
        }
    }
    // Pipes and conduit run cleanly underneath the 5.01..5.21 m bronze ceiling beams.
    for (z, y, r, f) in [
        (10.05, 4.90, 0.055, CREAM),
        (10.24, 4.93, 0.030, COPPER),
        (10.36, 4.95, 0.018, TIN),
        (16.45, 4.90, 0.070, CREAM),
    ] {
        m.rod(f, v(-23.6, y, z), v(23.6, y, z), r, r, 14);
        for i in 0..12 {
            let x = -22. + 4. * i as f32;
            m.apply(v(x, y, z), Quat::from_rotation_z(HALF_PI), |m| {
                m.ring(IRON, V::ZERO, r + 0.004, 0.006, 16)
            });
            m.rod(IRON, v(x, y + r, z), v(x, 5.21, z), 0.006, 0.006, 6);
        }
    }
    for x in [-14.6, 8.6] {
        // Floor-to-ceiling copper downpipes with floor flanges and wall brackets.
        m.rod(
            COPPER,
            v(x, 5.21, 16.72),
            v(x, 0.0, 16.72),
            0.024,
            0.024,
            12,
        );
        m.disc(BRONZE, v(x, 0.014, 16.72), 0.046, 0.028, 16);
        for by in [1.65, 3.60] {
            m.ring(BRONZE, v(x, by, 16.72), 0.028, 0.007, 14);
            m.block(BRONZE, v(x, by, 16.785), v(0.028, 0.022, 0.11), 0.003);
            m.block(BRONZE, v(x, by, 16.832), v(0.068, 0.044, 0.010), 0.002);
        }
        m.apply(v(x, 1.05, 16.72), Quat::IDENTITY, |m| {
            m.oval(BRONZE, V::ZERO, V::splat(0.040), 12);
            m.apply(V::Z * -0.05, Quat::from_rotation_x(HALF_PI), |m| {
                m.ring(RED, V::ZERO, 0.055, 0.008, 18)
            });
        });
    }
    // Stamped enamel bay plaques framed in bronze rings with mounting rivets.
    for (i, x) in [-18., -12., -6., 6., 12., 18.].into_iter().enumerate() {
        m.apply(v(x, 2.96, 16.83), yaw(PI), |m| {
            m.apply(V::Z * 0.006, Quat::from_rotation_x(HALF_PI), |m| {
                m.disc(BRONZE, V::ZERO, 0.232, 0.010, 36);
                m.disc(CREAM, V::Y * 0.004, 0.210, 0.010, 36);
            });
            for r in [0.184, 0.170] {
                m.apply(V::Z * 0.0155, Quat::from_rotation_x(HALF_PI), |m| {
                    m.ring(PRINT, V::ZERO, r, 0.0035, 48)
                });
            }
            for k in 0..4 {
                let a = (k as f32 + 0.5) * HALF_PI;
                m.oval(
                    GOLD,
                    v(a.cos() * 0.197, a.sin() * 0.197, 0.016),
                    v(0.006, 0.006, 0.004),
                    8,
                );
            }
            let dot = |[x, y]: [i8; 2]| v(x as f32, y as f32, 0.) * 0.0021 + V::Z * 0.016;
            for pair in DIGITS[i].windows(2) {
                m.rod(PRINT, dot(pair[0]), dot(pair[1]), 0.011, 0.011, 8);
                m.oval(PRINT, dot(pair[1]), V::splat(0.011), 8);
            }
        });
        // A solid triangular chock wedged cleanly in front of the front tyre (z ~ 11.79).
        let c = v(x + 0.80, 0., 11.68 + 0.03 * (i % 3) as f32);
        // Sloped ramp rising towards +Z (the tyre tread), vertical rear face, and closed side cheeks.
        m.grid(OAK, 1, 1, false, |u, t| {
            c + v((u - 0.5) * 0.13, 0.008 + 0.092 * t, 0.16 * t)
        });
        m.block(OAK, c + v(0., 0.05, 0.165), v(0.13, 0.10, 0.016), 0.003);
        for side in [-1., 1.] {
            m.grid(OAK, 1, 1, false, |u, t| {
                let s = if side > 0. { u } else { 1. - u };
                c + v(side * 0.065, (0.008 + 0.092 * s) * t, 0.16 * s)
            });
        }
    }
}

/// One to six, as a signwriter pulls them. Fifty is half the height.
const DIGITS: [&[[i8; 2]]; 6] = [
    &[[-14, 30], [6, 50], [6, -50]],
    &[
        [-28, 26],
        [-19, 44],
        [4, 50],
        [25, 38],
        [25, 14],
        [-28, -50],
        [30, -50],
    ],
    &[
        [-27, 42],
        [0, 50],
        [24, 37],
        [21, 12],
        [-4, 4],
        [23, -8],
        [28, -31],
        [2, -50],
        [-28, -41],
    ],
    &[[12, -50], [12, 50], [-30, -20], [30, -20]],
    &[
        [25, 50],
        [-20, 50],
        [-24, 7],
        [4, 13],
        [26, -6],
        [24, -36],
        [-2, -50],
        [-28, -40],
    ],
    &[
        [18, 48],
        [-9, 40],
        [-26, 8],
        [-27, -28],
        [-4, -50],
        [23, -38],
        [27, -14],
        [6, 4],
        [-20, -6],
        [-27, -28],
    ],
];

/// A kitchen pendant in green enamel, white inside. The origin is its rim.
fn pendant(m: &mut Model) {
    let green = surface("enamel", 0x1f3b33, 24, 4);
    m.turn(
        green,
        V::ZERO,
        40,
        &[
            (0.296, 0.004),
            (0.302, 0.),
            (0.305, 0.006),
            (0.298, 0.022),
            (0.255, 0.085),
            (0.160, 0.150),
            (0.075, 0.185),
            (0.058, 0.205),
            (0.058, 0.270),
            (0.030, 0.290),
            (0., 0.292),
        ],
    );
    m.turn(
        surface("enamel", 0xf6f1e6, 26, 2).lit(5),
        V::ZERO,
        40,
        &[
            (0., 0.176),
            (0.075, 0.172),
            (0.155, 0.138),
            (0.250, 0.074),
            (0.294, 0.006),
        ],
    );
    m.oval(
        surface("filament", 0xfff1dc, 25, 0).lit(36),
        V::Y * 0.075,
        v(0.052, 0.068, 0.052),
        20,
    );
    m.disc(BRONZE, V::Y * 0.278, 0.062, 0.018, 24);
    m.rod(IRON, V::Y * 0.28, V::Y * 2.45, 0.007, 0.007, 8);
}

/// The good service, on show to the hall: a marble ledge, two shelves of plates
/// and a brass lamp over them. It hangs on the wall behind it, at z 0.
fn plate_rack(m: &mut Model, seed: u32) {
    let cobalt = surface("porcelain", 0x27427a, 20, 2);
    let ivy = surface("porcelain", 0x2c6147, 20, 2);
    let stone = surface("stone", 0xe6dcc8, 22, 0);
    m.block(OAK, v(0., 1.685, 0.012), v(1.16, 1.25, 0.024), 0.002);
    for s in [-1., 1.] {
        m.block(OAK, v(s * 0.58, 1.685, 0.085), v(0.034, 1.25, 0.165), 0.004);
        let x = s * 0.46;
        let bracket = [
            v(x, 0.80, 0.),
            v(x, 0.82, 0.12),
            v(x, 0.90, 0.17),
            v(x, 1.02, 0.18),
        ];
        m.arc(BRONZE, bracket, 0.010, 0.008, 12);
    }
    m.block(stone, v(0., 1.040, 0.108), v(1.30, 0.044, 0.216), 0.008);
    for y in [1.470, 1.900] {
        m.block(OAK, v(0., y, 0.085), v(1.13, 0.024, 0.150), 0.003);
        m.rod(
            GOLD,
            v(-0.565, y + 0.055, 0.150),
            v(0.565, y + 0.055, 0.150),
            0.004,
            0.004,
            8,
        );
    }
    m.block(OAK, v(0., 2.325, 0.100), v(1.24, 0.044, 0.200), 0.006);
    m.block(OAK, v(0., 2.360, 0.112), v(1.31, 0.026, 0.226), 0.006);

    let mut stood = |x: f32, y: f32, r: f32, glaze: Finish| {
        let lean: f32 = 0.20;
        let up = v(0., lean.cos(), -lean.sin());
        m.apply(
            v(x, y, 0.115) + up * r,
            Quat::from_rotation_x(HALF_PI - lean),
            |m| {
                plate(m, V::ZERO, r);
                // A painted border between fine lines, and a flower in the well.
                let slope = 0.012 / 0.34;
                for (f, outer, inner) in [
                    (GOLD, 0.985, 0.955),
                    (glaze, 0.925, 0.815),
                    (glaze, 0.780, 0.765),
                ] {
                    let ring = [outer, inner].map(|k| (r * k, 0.0098 + slope * (k - 0.66)));
                    m.turn(f, V::ZERO, 40, &ring);
                }
                for k in 0..7 {
                    let (f, c, wide) = if k == 6 {
                        (GOLD, V::ZERO, 0.055)
                    } else {
                        (glaze, radial(k as f32 * TAU / 6.) * r * 0.145, 0.070)
                    };
                    m.turn(f, c, 10, &[(r * wide, 0.0088), (0., 0.0098)]);
                }
            },
        );
    };
    let [near, far] = if seed.is_multiple_of(2) {
        [cobalt, ivy]
    } else {
        [ivy, cobalt]
    };
    for i in 0..4 {
        stood(-0.411 + 0.274 * i as f32, 1.482, 0.133, near);
    }
    for i in 0..3 {
        stood(-0.366 + 0.366 * i as f32, 1.912, 0.170, far);
    }

    // Cups on hooks, and below them what goes out next.
    for i in 0..6 {
        let x = -0.45 + 0.18 * i as f32;
        m.rod(
            GOLD,
            v(x, 1.458, 0.110),
            v(x, 1.428, 0.110),
            0.003,
            0.003,
            6,
        );
        m.apply(v(x, 1.400, 0.110), Quat::from_rotation_z(1.9), |m| {
            m.turn(
                CHINA,
                v(0., -0.030, 0.),
                16,
                &[
                    (0., 0.),
                    (0.022, 0.),
                    (0.037, 0.050),
                    (0.034, 0.050),
                    (0.018, 0.006),
                    (0., 0.006),
                ],
            );
        });
    }
    let side = if seed.is_multiple_of(2) { 1. } else { -1. };
    stockpot(m, v(side * 0.40, 1.062, 0.110), 0.078, 0.105, true);
    for k in 0..6 {
        plate(m, v(side * -0.41, 1.062 + 0.012 * k as f32, 0.112), 0.098);
    }
    m.turn(
        CHINA,
        v(0., 1.062, 0.110),
        28,
        &[
            (0., 0.),
            (0.052, 0.),
            (0.034, 0.018),
            (0.088, 0.052),
            (0.098, 0.090),
            (0.102, 0.096),
            (0.086, 0.118),
            (0.040, 0.136),
            (0.012, 0.142),
            (0.017, 0.156),
            (0., 0.166),
        ],
    );
    m.turn(
        near,
        v(0., 1.062, 0.110),
        28,
        &[(0.0935, 0.066), (0.0985, 0.086)],
    );

    for x in [-0.20, 0.20] {
        let arm = [
            v(x, 2.37, 0.10),
            v(x, 2.50, 0.12),
            v(x, 2.52, 0.28),
            v(x, 2.450, 0.30),
        ];
        m.arc(GOLD, arm, 0.008, 0.006, 12);
    }
    // An enamelled shade, open below, between brass caps.
    let shade = surface("enamel", 0x1f3b33, 24, 4);
    m.grid(shade, 14, 1, false, |u, t| {
        let (y, z) = (PI * (1.08 * u - 0.04)).sin_cos();
        v(mix(0.32, -0.32, t), 2.425 + 0.044 * y, 0.297 + 0.044 * z)
    });
    for s in [-1., 1.] {
        m.oval(GOLD, v(s * 0.322, 2.436, 0.297), v(0.010, 0.030, 0.042), 14);
    }
    let lit = surface("filament", 0xffd9a0, 25, 0).lit(30);
    m.block(lit, v(0., 2.413, 0.297), v(0.58, 0.010, 0.030), 0.003);
}

/// A standing lamp: a lapis needle on four gilt balls, carrying a lantern.
fn obelisk(m: &mut Model) {
    let lapis = surface("stone", 0x22396e, 17, 0);
    let dark = surface("stone", 0x2b2527, 19, 0);
    m.block(dark, V::Y * 0.05, v(0.72, 0.10, 0.72), 0.010);
    m.block(dark, V::Y * 0.29, v(0.54, 0.38, 0.54), 0.008);
    for (y, w, h) in [
        (0.118, 0.61, 0.036),
        (0.148, 0.575, 0.024),
        (0.49, 0.60, 0.036),
        (0.518, 0.56, 0.02),
    ] {
        m.block(GOLD, V::Y * y, v(w, h, w), 0.009);
    }
    let half = |y: f32| 0.205 - 0.088 * (y - 0.62) / 2.16;
    for k in 0..4 {
        m.apply(V::ZERO, yaw(k as f32 * HALF_PI), |m| {
            m.oval(GOLD, v(0.155, 0.573, 0.155), V::splat(0.048), 14);
            // Chamfered faces, so an edge always carries a line of light.
            m.grid(lapis, 1, 1, false, |u, t| {
                let y = 0.62 + 2.16 * t;
                v((2. * u - 1.) * (half(y) - 0.012), y, half(y))
            });
            m.grid(GOLD, 1, 1, false, |u, t| {
                let y = 0.62 + 2.16 * t;
                let (a, b) = (half(y) - 0.012, half(y));
                v(mix(a, b, u), y, mix(b, a, u))
            });
            // A wreath and a trophy of leaves on every side.
            m.apply(v(0., 0.30, 0.272), Quat::from_rotation_x(HALF_PI), |m| {
                m.ring(GOLD, V::ZERO, 0.085, 0.010, 28);
                for i in 0..16 {
                    let a = i as f32 * TAU / 16.;
                    m.apply(radial(a) * 0.085, yaw(a + 1.2), |m| {
                        m.oval(GOLD, V::ZERO, v(0.009, 0.007, 0.024), 7)
                    });
                }
            });
            for i in 0..7 {
                let y = 0.80 + 0.13 * i as f32;
                for s in [-1., 1.] {
                    let turn = Quat::from_rotation_z(-0.75 * s);
                    let c = v(0.034 * s, y, half(y) + 0.004);
                    let long = 0.050 - 0.004 * i as f32;
                    m.apply(c, turn, |m| m.oval(GOLD, V::ZERO, v(0.014, long, 0.007), 8));
                }
            }
            m.rod(
                GOLD,
                v(0., 0.72, half(0.72)),
                v(0., 1.72, half(1.72)),
                0.006,
                0.004,
                7,
            );
        });
    }
    for y in [0.632, 1.98, 2.77] {
        let w = 2. * half(y) + 0.022;
        m.block(GOLD, V::Y * y, v(w, 0.030, w), 0.008);
    }
    let opal = surface("linen", 0xf6ddb0, 62, 0).lit(16);
    m.turn(
        GOLD,
        V::Y * 2.785,
        24,
        &[
            (0., 0.),
            (0.05, 0.),
            (0.035, 0.035),
            (0.10, 0.07),
            (0.15, 0.085),
            (0.15, 0.10),
            (0., 0.10),
        ],
    );
    let corner = |i: usize, r: f32, y: f32| radial(i as f32 * TAU / 6.) * r + V::Y * y;
    for i in 0..6 {
        m.grid(opal, 1, 1, false, |u, t| {
            let (r, y) = (mix(0.118, 0.150, t), 2.885 + 0.30 * t);
            corner(i, r, y).lerp(corner(i + 1, r, y), u)
        });
        m.rod(
            GOLD,
            corner(i, 0.122, 2.88),
            corner(i, 0.154, 3.19),
            0.007,
            0.007,
            7,
        );
        m.oval(GOLD, corner(i, 0.156, 3.212), v(0.012, 0.022, 0.012), 8);
        m.rod(
            GOLD,
            corner(i, 0.152, 3.19),
            corner(i + 1, 0.152, 3.19),
            0.008,
            0.008,
            7,
        );
    }
    m.turn(
        GOLD,
        V::Y * 3.19,
        6,
        &[
            (0.150, 0.),
            (0.10, 0.045),
            (0.035, 0.085),
            (0.02, 0.10),
            (0., 0.10),
        ],
    );
    m.oval(GOLD, V::Y * 3.312, v(0.020, 0.032, 0.020), 12);
}
/// The chair nobody at a wedding dares to sit in.
fn throne(m: &mut Model) {
    let cloth = surface("velvet", 0x7a1c34, 76, 0);
    solid(m, v(0., 0.34, 0.), v(0.966, 0.68, 0.812));
    m.block(GOLD, v(0., 0.44, 0.01), v(0.84, 0.11, 0.70), 0.016);
    m.grid(cloth, 18, 14, false, |u, t| {
        let (x, z) = (2. * u - 1., 1. - 2. * t);
        let puff = ((1. - x.powi(6)) * (1. - z.powi(6))).max(0.).powf(0.4);
        v(0.39 * x, 0.485 + 0.135 * puff, 0.01 + 0.325 * z)
    });
    for s in [-1., 1.] {
        for front in [-1., 1.] {
            let top = v(0.37 * s, 0.42, 0.01 + 0.30 * front);
            let foot = top * v(1.04, 0., 1.10);
            let knee = top + v(0.035 * s, -0.10, 0.035 * front);
            m.arc(
                GOLD,
                [
                    top,
                    knee,
                    foot + V::Y * 0.16 - v(0.03 * s, 0., 0.03 * front),
                    foot + V::Y * 0.03,
                ],
                0.046,
                0.020,
                14,
            );
            m.oval(GOLD, foot + V::Y * 0.030, v(0.038, 0.030, 0.042), 12);
        }
        // Arms end in a scroll and carry a worn pad.
        let back = v(0.42 * s, 0.86, -0.28);
        let hand = v(0.445 * s, 0.80, 0.30);
        m.arc(
            GOLD,
            [
                back,
                back + v(0.02 * s, 0., 0.2),
                hand + v(0., 0.07, -0.14),
                hand,
            ],
            0.026,
            0.030,
            18,
        );
        m.arc(
            GOLD,
            [
                v(0.40 * s, 0.49, 0.20),
                v(0.47 * s, 0.60, 0.16),
                v(0.43 * s, 0.70, 0.30),
                hand,
            ],
            0.030,
            0.026,
            14,
        );
        m.apply(hand, Quat::from_rotation_z(HALF_PI), |m| {
            m.ring(GOLD, V::ZERO, 0.026, 0.018, 16);
            m.disc(GOLD, V::ZERO, 0.024, 0.036, 14);
        });
        m.tube(cloth, 12, 14, |t| {
            let p = bezier(
                [
                    back,
                    back + v(0.02 * s, 0., 0.2),
                    hand + v(0., 0.07, -0.14),
                    hand,
                ],
                0.18 + 0.56 * t,
            );
            (
                p + V::Y * 0.018,
                0.034 * (1. - (2. * t - 1.).powi(8)).max(0.).powf(0.3),
            )
        });
        m.arc(
            GOLD,
            [
                v(0.38 * s, 0.44, -0.33),
                v(0.42 * s, 0.9, -0.33),
                v(0.39 * s, 1.6, -0.40),
                v(0.36 * s, 1.86, -0.42),
            ],
            0.034,
            0.028,
            22,
        );
        m.oval(GOLD, v(0.36 * s, 1.92, -0.42), v(0.036, 0.055, 0.036), 14);
        m.arc(
            GOLD,
            [
                v(0.35 * s, 1.84, -0.42),
                v(0.28 * s, 2.02, -0.42),
                v(0.13 * s, 1.92, -0.42),
                v(0., 2.07, -0.42),
            ],
            0.028,
            0.034,
            20,
        );
    }
    let lean = |y: f32| -0.325 - 0.09 * ((y - 0.6) / 1.26).max(0.).powf(1.5);
    // Buttoned in a diamond. Folds run from one button to the next.
    m.grid(cloth, 36, 48, false, |u, t| {
        let (x, y) = (
            2. * u - 1.,
            mix(0.60, 1.86 + 0.09 * (1. - (2. * u - 1.).powi(2)), t),
        );
        let (a, b) = (3. * x + 5. * t, 3. * x - 5. * t);
        let tuft = ((a * PI * 0.5).sin() * (b * PI * 0.5).sin())
            .abs()
            .powf(0.45);
        let edge = ((1. - x.powi(8)) * (1. - (2. * t - 1.).powi(8)))
            .max(0.)
            .powf(0.4);
        v(0.355 * x, y, lean(y) + edge * (0.026 + 0.034 * tuft))
    });
    m.grid(DARK_OAK, 1, 8, false, |u, t| {
        let y = mix(0.45, 1.88, t);
        v(0.37 * (1. - 2. * u), y, lean(y) - 0.02)
    });
    m.block(GOLD, v(0., 0.585, -0.318), v(0.74, 0.05, 0.05), 0.012);
    for i in 0..9 {
        let a = (i as f32 - 4.) * 0.30;
        let d = v(a.sin(), a.cos(), 0.);
        m.apply(
            v(0., 2.09, -0.41) + d * 0.066,
            Quat::from_rotation_z(-a),
            |m| m.oval(GOLD, V::ZERO, v(0.016, 0.050, 0.016), 9),
        );
    }
    m.oval(GOLD, v(0., 2.07, -0.40), v(0.050, 0.040, 0.030), 14);
}
/// A parlour palm in a glazed pot. FLORA's trees stay outdoors.
fn palm(m: &mut Model, base: V, tall: f32, rng: &mut Random) {
    let leaf = surface("silk", 0x35502f, 58, 0);
    let glaze = surface("porcelain", 0x24574f, 17, 4);
    let r = 0.17 * tall;
    m.turn(
        glaze,
        base,
        32,
        &[
            (0., 0.),
            (r * 0.62, 0.),
            (r * 0.70, 0.015),
            (r * 0.66, 0.03),
            (r * 1.05, r * 0.9),
            (r * 1.0, r * 1.35),
            (r * 1.12, r * 1.45),
            (r * 1.12, r * 1.53),
            (r * 0.95, r * 1.5),
            (0., r * 1.35),
        ],
    );
    let root = base + V::Y * r * 1.35;
    m.disc(HIDE, root, r * 0.95, 0.01, 20);
    for i in 0..15 {
        let a = i as f32 * 2.4 + rng.span(-0.2, 0.2);
        let out = rng.span(0.30, 0.62) * tall;
        let up = tall * rng.span(0.55, 1.05) - 0.5 * out;
        let d = radial(a);
        let path = [
            root,
            root + d * out * 0.12 + V::Y * up * 0.8,
            root + d * out * 0.6 + V::Y * up * 1.15,
            root + d * out + V::Y * up * 0.72,
        ];
        m.arc(leaf, path, 0.0045, 0.0015, 12);
        let side = d.cross(V::Y);
        // Separate leaflets, each a folded blade off the rib.
        for k in 0..15 {
            let t = 0.34 + 0.044 * k as f32;
            let p = bezier(path, t);
            let along = (bezier(path, (t + 0.02).min(1.)) - p).normalize_or_zero();
            let long = tall * 0.20 * ((t - 0.24) * 3.9).sin().max(0.15);
            for s in [-1., 1.] {
                let tip = (side * s * 0.86 + along * 0.62 - V::Y * 0.30).normalize() * long;
                let width = along * 0.011 * tall;
                for (flip, drop) in [(1., 0.), (-1., 0.0006)] {
                    m.grid(leaf, 1, 2, false, |u, q| {
                        let w = (1. - q) * (0.3 + q) * 2.4;
                        let edge = if s * flip > 0. { 0.5 - u } else { u - 0.5 };
                        p + tip * q + width * edge * 2. * w - V::Y * (0.16 * long * q * q + drop)
                    });
                }
            }
        }
    }
}
fn armchair(m: &mut Model) {
    let cloth = surface("velvet", 0x6b2536, 74, 0);
    solid(m, v(0., 0.42, 0.), v(0.78, 0.84, 0.76));
    m.block(cloth, v(0., 0.27, 0.02), v(0.72, 0.24, 0.68), 0.05);
    m.block(cloth, v(0., 0.43, 0.06), v(0.54, 0.15, 0.58), 0.065);
    for s in [-1., 1.] {
        m.tube(cloth, 16, 14, |t| {
            let r = 0.075 - 0.02 * (2. * t - 1.).powi(8);
            (v(0.33 * s, 0.58 - 0.02 * t, -0.28 + 0.62 * t), r)
        });
        m.block(cloth, v(0.33 * s, 0.42, 0.03), v(0.11, 0.30, 0.62), 0.04);
        for z in [-0.28, 0.32] {
            m.rod(
                DARK_OAK,
                v(0.31 * s, 0., z),
                v(0.30 * s, 0.16, z),
                0.015,
                0.026,
                10,
            );
        }
    }
    m.grid(cloth, 28, 16, true, |u, t| {
        let (s, c) = (TAU * u).sin_cos();
        let y = 0.42 + 0.52 * t;
        let w = 0.345 * (1. - 0.20 * t.powi(4)) * (1. - (2. * t - 1.).powi(12)).max(0.).powf(0.3);
        let button = 0.012 * ((s * 9.).cos() * (t * 16.).cos()).max(0.) * c.max(0.);
        v(s * w, y, -0.29 - 0.07 * t + c * 0.085 - button)
    });
}
/// A marble-topped hall table with its lamp lit, back to the wall.
fn console(m: &mut Model) {
    solid(m, v(0., 0.42, 0.21), v(1.16, 0.84, 0.40));
    m.block(
        surface("stone", 0x2c3a36, 21, 0),
        v(0., 0.83, 0.21),
        v(1.18, 0.030, 0.42),
        0.008,
    );
    m.block(DARK_OAK, v(0., 0.755, 0.21), v(1.08, 0.12, 0.36), 0.008);
    m.block(GOLD, v(0., 0.755, 0.392), v(0.34, 0.045, 0.006), 0.003);
    for (x, z) in [(-0.50, 0.06), (0.50, 0.06), (-0.50, 0.36), (0.50, 0.36)] {
        let foot = v(x * 1.06, 0., z);
        let knee = v(x, 0.70, z);
        m.arc(
            DARK_OAK,
            [
                foot,
                foot + v(-x * 0.16, 0.22, 0.),
                knee + v(x * 0.10, -0.18, 0.),
                knee,
            ],
            0.014,
            0.026,
            12,
        );
        m.oval(GOLD, foot + V::Y * 0.018, v(0.022, 0.018, 0.022), 10);
    }
    let c = v(-0.38, 0.845, 0.20);
    m.turn(
        BRONZE,
        c,
        22,
        &[
            (0., 0.),
            (0.075, 0.),
            (0.075, 0.012),
            (0.03, 0.03),
            (0.016, 0.06),
            (0.030, 0.12),
            (0.014, 0.17),
            (0.010, 0.34),
            (0., 0.34),
        ],
    );
    m.turn(
        surface("linen", 0xf3d9a4, 78, 0).lit(7),
        c,
        30,
        &[(0.155, 0.29), (0.085, 0.50)],
    );
    for (r, y) in [(0.155, 0.29), (0.085, 0.50)] {
        m.ring(GOLD, c + V::Y * y, r, 0.004, 30);
    }
}
fn landing(m: &mut Model) {
    let mut rng = Random::new(98);
    // Supper trays tucked neatly beside the jambs of Suites 301 and 303 for collection.
    for (i, z) in [-4.95, 3.02].into_iter().enumerate() {
        m.apply(v(23.34, 0.002, z), yaw(-1.54 + 0.12 * i as f32), |m| {
            m.block(TIN, V::Y * 0.012, v(0.56, 0.012, 0.40), 0.005);
            for s in [-1., 1.] {
                m.rod(
                    TIN,
                    v(0.28 * s, 0.028, -0.18),
                    v(0.28 * s, 0.028, 0.18),
                    0.008,
                    0.008,
                    8,
                );
                m.rod(
                    TIN,
                    v(-0.28, 0.028, 0.2 * s),
                    v(0.28, 0.028, 0.2 * s),
                    0.008,
                    0.008,
                    8,
                );
            }
            m.turn(
                CHINA,
                v(-0.09, 0.018, 0.03),
                32,
                &[
                    (0., 0.),
                    (0.09, 0.),
                    (0.135, 0.014),
                    (0.136, 0.018),
                    (0.095, 0.008),
                    (0., 0.006),
                ],
            );
            let sauce = surface("wax", 0x6d2c18, 28, 0);
            m.disc(sauce, v(-0.06, 0.026, 0.05), 0.045, 0.002, 14);
            for k in 0..7 {
                let c = v(-0.12, 0.030, 0.0) + radial(k as f32 * 2.4) * rng.span(0.01, 0.06);
                m.oval(
                    surface("wax", 0xc79a5a, 77, 0),
                    c,
                    V::splat(rng.span(0.004, 0.012)),
                    6,
                );
            }
            m.block(STEEL, v(-0.10, 0.034, -0.02), v(0.19, 0.003, 0.014), 0.001);
            m.block(STEEL, v(-0.04, 0.034, 0.09), v(0.17, 0.003, 0.012), 0.001);
            m.grid(CLOTH, 12, 10, false, |u, t| {
                let h = 0.05 * ((u * 7.).sin() * (t * 5. + u).cos()).abs();
                v(
                    0.17 + 0.16 * (u - 0.5) + 0.02 * (t * 7.).sin(),
                    0.022 + h,
                    0.06 - 0.2 * (t - 0.5),
                )
            });
            glass(m, v(0.18, 0.018, -0.13), i == 0);
            if i == 0 {
                // The cover, set down neatly beside the tray.
                m.turn(
                    TIN,
                    v(0.41, 0., 0.06),
                    30,
                    &[
                        (0.15, 0.),
                        (0.15, 0.012),
                        (0.138, 0.07),
                        (0.09, 0.12),
                        (0., 0.135),
                    ],
                );
                m.oval(BRONZE, v(0.41, 0.15, 0.06), v(0.016, 0.018, 0.016), 12);
            } else {
                bottle(m, v(-0.33, 0.018, -0.12), 2);
            }
        });
    }
    // Shoes left out to be polished, and a card on the handle.
    for (z, f, heel) in [
        (-2.52, PATENT, 0.022),
        (1.42, SATIN, 0.072),
        (7.12, HIDE, 0.022),
    ] {
        shoe(m, f, v(23.30, 0., z), -1.52, heel);
        shoe(m, f, v(23.29, 0., z + 0.115), -1.70, heel);
    }
    // Do-not-disturb card with a collar hooked cleanly over Suite 302's brass lever handle.
    m.apply(v(23.50, 1.0, -1.42), yaw(-HALF_PI), |m| {
        m.block(RED, v(0., -0.10, 0.055), v(0.074, 0.175, 0.0024), 0.001);
        for sx in [-0.024, 0.024] {
            m.block(RED, v(sx, 0.006, 0.055), v(0.016, 0.044, 0.0024), 0.001);
        }
        m.block(RED, v(0., 0.028, 0.055), v(0.064, 0.014, 0.0024), 0.001);
        m.block(GOLD, v(0., -0.095, 0.0564), v(0.058, 0.004, 0.0006), 0.);
        m.block(PAPER, v(0., -0.115, 0.0565), v(0.048, 0.007, 0.0006), 0.);
        m.block(PAPER, v(0., -0.135, 0.0565), v(0.036, 0.006, 0.0006), 0.);
    });
    // Hall table: lamp, a letter nobody finished, the key to 304.
    m.apply(v(12.3, 0., 8.83), yaw(PI), |m| {
        console(m);
        page(m, v(0.06, 0.846, 0.23), 0.17, 0.23, 0.28, 9);
        page(m, v(0.19, 0.847, 0.18), 0.17, 0.23, -0.12, 6);
        m.rod(
            PATENT,
            v(0.03, 0.853, 0.33),
            v(0.15, 0.853, 0.28),
            0.005,
            0.003,
            8,
        );
        m.apply(v(0.40, 0.848, 0.26), yaw(0.7), |m| {
            m.ring(BRONZE, V::Y * 0.004, 0.018, 0.003, 16);
            m.rod(
                BRONZE,
                v(0.018, 0.004, 0.),
                v(0.075, 0.004, 0.),
                0.0035,
                0.0035,
                7,
            );
            m.block(
                BRONZE,
                v(0.070, 0.004, 0.009),
                v(0.014, 0.003, 0.016),
                0.001,
            );
            m.block(HIDE, v(-0.055, 0.004, 0.), v(0.070, 0.005, 0.030), 0.002);
        });
        glass(m, v(0.47, 0.845, 0.12), true);
    });
    m.apply(v(23.80, 0., 0.25), yaw(-HALF_PI), |m| {
        console(m);
        // The day's post, and flowers that came for nobody on this floor.
        for i in 0..5 {
            let c = v(0.05 + 0.012 * i as f32, 0.847 + 0.003 * i as f32, 0.24);
            sheet(
                m,
                [PAPER, CREAM][i % 2],
                c,
                v(0.19, 0.0025, 0.12),
                0.35 * i as f32,
            );
        }
        m.turn(
            surface("porcelain", 0x2d5a63, 15, 4),
            v(0.36, 0.845, 0.20),
            26,
            &[
                (0., 0.),
                (0.045, 0.),
                (0.075, 0.08),
                (0.062, 0.17),
                (0.032, 0.21),
                (0.045, 0.25),
                (0.038, 0.25),
                (0., 0.20),
            ],
        );
        for i in 0..11 {
            let a = i as f32 * 2.4;
            let tip =
                v(0.36, 1.27 + 0.05 * (i % 3) as f32, 0.20) + radial(a) * (0.05 + 0.012 * i as f32);
            let droop = v(0., -0.012 * i as f32, 0.);
            m.rod(
                food(0x4b6a33, 60),
                v(0.36, 1.06, 0.20),
                tip + droop,
                0.003,
                0.002,
                5,
            );
            for k in 0..7 {
                let d = radial(k as f32 * TAU / 7.) * 0.020;
                m.oval(SATIN, tip + droop + d, v(0.018, 0.010, 0.018), 7);
            }
            m.oval(
                food(0xd8b04a, 70),
                tip + droop + V::Y * 0.004,
                V::splat(0.009),
                7,
            );
        }
    });
    // Somebody meant to come straight back for this coat.
    m.apply(v(13.72, 0., 8.24), yaw(PI + 0.38), |m| {
        armchair(m);
        m.grid(CAMEL, 22, 26, false, |u, t| {
            // Over the back, down the seat and off the front edge.
            let path = [
                v(0., 0.62, -0.48),
                v(0., 1.00, -0.42),
                v(0., 0.82, -0.21),
                v(0., 0.55, -0.08),
                v(0., 0.545, 0.16),
                v(0., 0.535, 0.37),
                v(0., 0.42, 0.435),
                v(0., 0.22, 0.44),
            ];
            let s = t * (path.len() - 1) as f32;
            let i = (s as usize).min(path.len() - 2);
            let k = s - i as f32;
            let p = path[i].lerp(path[i + 1], k * k * (3. - 2. * k));
            let x = (u - 0.5) * (0.50 - 0.10 * (t - 0.4).abs()) + 0.06 * (t * 5.).sin();
            p + v(
                x,
                0.006 * (u * 13. + t * 6.).sin() - 0.012 * (2. * u - 1.).powi(4),
                0.010 * (u * 13.).cos(),
            )
        });
        tag(m, v(0.16, 0.50, 0.34), 0.4);
    });
    // Porter's cart: a brass cage over somebody's whole life.
    m.apply(v(16.4, 0., 8.12), yaw(0.05), |m| {
        solid(m, v(0., 0.5, 0.), v(1.16, 1.0, 0.62));
        m.block(
            surface("velvet", 0x5c1f2c, 88, 0),
            v(0., 0.24, 0.),
            v(1.08, 0.022, 0.54),
            0.006,
        );
        m.block(BRONZE, v(0., 0.215, 0.), v(1.14, 0.035, 0.60), 0.012);
        for (x, z) in [(-0.44, 0.2), (0.44, 0.2), (-0.44, -0.2), (0.44, -0.2)] {
            m.apply(v(x, 0.085, z), Quat::from_rotation_x(HALF_PI), |m| {
                m.disc(RUBBER, V::ZERO, 0.085, 0.032, 22)
            });
            m.rod(BRONZE, v(x, 0.10, z), v(x, 0.21, z), 0.012, 0.016, 8);
        }
        for s in [-1., 1.] {
            for z in [-0.25, 0.25] {
                m.arc(
                    GOLD,
                    [
                        v(0.53 * s, 0.23, z),
                        v(0.56 * s, 1.45, z),
                        v(0.38 * s, 1.80, z),
                        v(0., 1.84, z),
                    ],
                    0.016,
                    0.016,
                    26,
                );
            }
        }
        m.rod(
            GOLD,
            v(0., 1.84, -0.25),
            v(0., 1.84, 0.25),
            0.016,
            0.016,
            10,
        );
        m.oval(GOLD, v(0., 1.89, 0.), v(0.034, 0.05, 0.034), 14);
        m.block(HIDE, v(-0.10, 0.36, 0.02), v(0.74, 0.21, 0.44), 0.03);
        for x in [-0.34, 0.14] {
            m.block(PATENT, v(x, 0.36, 0.02), v(0.035, 0.216, 0.446), 0.012);
            m.block(BRONZE, v(x, 0.41, 0.245), v(0.042, 0.032, 0.008), 0.003);
        }
        m.apply(v(-0.06, 0.555, 0.), yaw(0.12), |m| {
            m.block(
                surface("leather", 0x23414a, 47, 2),
                V::ZERO,
                v(0.60, 0.18, 0.38),
                0.026,
            );
            m.block(BRONZE, v(0., 0.02, 0.192), v(0.10, 0.03, 0.006), 0.003);
        });
        m.turn(
            surface("velvet", 0xa97f86, 78, 0),
            v(-0.12, 0.65, 0.),
            32,
            &[
                (0., 0.),
                (0.17, 0.),
                (0.172, 0.15),
                (0.178, 0.152),
                (0.178, 0.19),
                (0.168, 0.20),
                (0., 0.205),
            ],
        );
        m.block(HIDE, v(0.42, 0.34, -0.03), v(0.16, 0.19, 0.34), 0.05);
        tag(m, v(-0.30, 0.42, 0.255), 0.1);
        tag(m, v(0.10, 0.60, 0.21), -0.2);
        coat(m, WOOL, v(0.28, 1.80, 0.), 1.4, 0.86);
    });
    // Everybody in this corridor has waited for somebody on this seat.
    m.apply(v(18.2, 0., -5.7), Quat::IDENTITY, |m| {
        let cloth = surface("velvet", 0x5d2030, 78, 0);
        solid(m, v(0., 0.35, 0.), v(1.7, 0.7, 1.7));
        let ring = |m: &mut Model, f: Finish, n: usize, profile: &[(f32, f32)], tuft: f32| {
            m.grid(f, 96, n, true, |u, t| {
                let s = t * (profile.len() - 1) as f32;
                let i = (s as usize).min(profile.len() - 2);
                let (a, b) = (profile[i], profile[i + 1]);
                let k = s - i as f32;
                let dent = tuft * (u * TAU * 12.).cos().abs().powf(0.4) * (t * PI).sin();
                radial(u * TAU) * (mix(a.0, b.0, k) + dent) + V::Y * mix(a.1, b.1, k)
            });
        };
        ring(
            m,
            DARK_OAK,
            3,
            &[(0.80, 0.10), (0.83, 0.12), (0.83, 0.17), (0.80, 0.19)],
            0.,
        );
        ring(m, cloth, 4, &[(0.80, 0.18), (0.81, 0.34)], 0.006);
        ring(
            m,
            cloth,
            16,
            &[
                (0.82, 0.34),
                (0.86, 0.385),
                (0.85, 0.43),
                (0.78, 0.455),
                (0.38, 0.44),
            ],
            0.012,
        );
        ring(
            m,
            cloth,
            18,
            &[(0.36, 0.42), (0.33, 0.55), (0.25, 0.80), (0.215, 0.90)],
            0.022,
        );
        ring(
            m,
            DARK_OAK,
            5,
            &[
                (0.23, 0.89),
                (0.245, 0.91),
                (0.245, 0.94),
                (0.22, 0.955),
                (0., 0.955),
            ],
            0.,
        );
        for i in 0..8 {
            let p = radial(i as f32 * TAU / 8.) * 0.74;
            m.rod(DARK_OAK, p, p + V::Y * 0.12, 0.018, 0.030, 10);
        }
        for i in 0..150 {
            let a = i as f32 * TAU / 150.;
            m.rod(
                GOLD,
                radial(a) * 0.835 + V::Y * 0.175,
                radial(a) * 0.838 + V::Y * 0.09,
                0.0035,
                0.0045,
                4,
            );
        }
        palm(m, V::Y * 0.955, 0.86, &mut rng);
        // A glove, and a magazine that slid to the edge.
        m.apply(v(0.44, 0.462, 0.36), yaw(0.7), |m| {
            page(m, V::ZERO, 0.21, 0.28, 0., 8)
        });
    });
    for (x, z) in [(23.25, 8.32), (10.82, -7.32)] {
        solid(m, v(x, 0.3, z), v(0.46, 0.6, 0.46));
        palm(m, v(x, 0., z), 1.25, &mut rng);
    }
    // The housekeeper's cart, parked cleanly against the north wall clear of the terrace arch.
    m.apply(v(16.10, 0., -7.42), yaw(0.06), |m| {
        solid(m, v(0., 0.5, 0.), v(1.22, 1.0, 0.54));
        for (x, z) in [(-0.52, 0.2), (0.52, 0.2), (-0.52, -0.2), (0.52, -0.2)] {
            m.apply(v(x, 0.06, z), Quat::from_rotation_x(HALF_PI), |m| {
                m.disc(RUBBER, V::ZERO, 0.06, 0.026, 18)
            });
        }
        for x in [-0.58, 0.58] {
            m.block(DARK_OAK, v(x, 0.52, 0.), v(0.025, 0.84, 0.48), 0.006);
        }
        for y in [0.13, 0.52, 0.93] {
            m.block(DARK_OAK, v(0., y, 0.), v(1.16, 0.024, 0.48), 0.006);
        }
        for (i, x) in [-0.36, 0.0, 0.36].into_iter().enumerate() {
            linens(m, v(x, 0.142, 0.), 0.32, 0.38, 9 + 2 * i, 61 + i as u32);
            linens(m, v(x, 0.532, 0.), 0.30, 0.36, 12 - 2 * i, 71 + i as u32);
        }
        for i in 0..9 {
            let c = v(
                -0.44 + 0.062 * (i % 5) as f32,
                0.942,
                -0.12 + 0.09 * (i / 5) as f32,
            );
            let f = [SATIN, CREAM, surface("enamel", 0x6d8f86, 28, 3)][i % 3];
            m.turn(
                f,
                c,
                14,
                &[
                    (0., 0.),
                    (0.020, 0.),
                    (0.022, 0.09),
                    (0.010, 0.11),
                    (0.010, 0.13),
                    (0., 0.13),
                ],
            );
        }
        for i in 0..6 {
            let c = v(0.05 + 0.09 * i as f32, 0.975, -0.04);
            m.apply(c, Quat::from_rotation_x(HALF_PI), |m| {
                m.disc(CLOTH, V::ZERO, 0.038, 0.10, 18)
            });
        }
        m.grid(CLOTH, 22, 12, true, |u, t| {
            let r = 0.15 * (1. - 0.3 * t) * (1. + 0.06 * (u * TAU * 6.).sin());
            v(0.74, 0.92 - 0.72 * t, 0.) + radial(u * TAU) * r * v(0.9, 0., 1.35)
        });
    });
    // Benches between the doors, for shoes and parcels.
    for z in [-3.72, 4.55] {
        m.apply(v(23.42, 0., z), yaw(-HALF_PI), |m| {
            let cloth = surface("velvet", 0x5d2030, 78, 0);
            solid(m, v(0., 0.235, 0.), v(1.04, 0.47, 0.40));
            m.block(cloth, v(0., 0.415, 0.), v(1.02, 0.11, 0.38), 0.045);
            m.block(DARK_OAK, v(0., 0.345, 0.), v(0.98, 0.055, 0.35), 0.010);
            for (x, z) in [(-0.44, -0.13), (0.44, -0.13), (-0.44, 0.13), (0.44, 0.13)] {
                m.rod(
                    DARK_OAK,
                    v(x * 1.04, 0., z * 1.1),
                    v(x, 0.33, z),
                    0.012,
                    0.024,
                    12,
                );
                m.ring(GOLD, v(x * 1.002, 0.315, z), 0.026, 0.004, 14);
            }
            for i in 0..34 {
                m.oval(
                    GOLD,
                    v(-0.495 + 0.03 * i as f32, 0.372, 0.187),
                    v(0.006, 0.006, 0.004),
                    6,
                );
            }
        });
    }
    // Two chairs and a table nobody has cleared.
    m.apply(v(12.75, 0., -6.35), yaw(0.2), |m| {
        solid(m, v(0., 0.36, 0.), v(0.56, 0.72, 0.56));
        m.turn(
            DARK_OAK,
            V::ZERO,
            24,
            &[
                (0., 0.),
                (0.20, 0.),
                (0.205, 0.02),
                (0.08, 0.05),
                (0.030, 0.10),
                (0.045, 0.30),
                (0.024, 0.52),
                (0.05, 0.68),
                (0., 0.68),
            ],
        );
        m.turn(
            surface("stone", 0xb3a791, 18, 0),
            V::ZERO,
            40,
            &[
                (0., 0.68),
                (0.27, 0.68),
                (0.28, 0.69),
                (0.28, 0.705),
                (0.27, 0.715),
                (0., 0.715),
            ],
        );
        m.turn(
            CHINA,
            v(-0.09, 0.716, 0.05),
            24,
            &[
                (0.03, 0.),
                (0.07, 0.010),
                (0.072, 0.013),
                (0.03, 0.006),
                (0., 0.006),
            ],
        );
        m.turn(
            CHINA,
            v(-0.09, 0.722, 0.05),
            20,
            &[
                (0.02, 0.),
                (0.024, 0.006),
                (0.040, 0.045),
                (0.042, 0.052),
                (0.038, 0.050),
                (0.030, 0.035),
                (0., 0.035),
            ],
        );
        m.disc(HIDE, v(-0.09, 0.759, 0.05), 0.030, 0.002, 16);
        m.turn(
            TIN,
            v(0.10, 0.716, -0.06),
            24,
            &[
                (0., 0.),
                (0.055, 0.),
                (0.062, 0.05),
                (0.045, 0.13),
                (0.030, 0.17),
                (0.034, 0.18),
                (0.012, 0.20),
                (0., 0.21),
            ],
        );
        m.arc(
            TIN,
            [
                v(0.15, 0.76, -0.06),
                v(0.23, 0.78, -0.06),
                v(0.20, 0.88, -0.06),
                v(0.25, 0.90, -0.06),
            ],
            0.010,
            0.006,
            12,
        );
        page(m, v(0.05, 0.717, 0.15), 0.15, 0.20, 0.5, 7);
    });
    for (x, z, turn) in [(11.90, -6.10, 1.35), (13.60, -6.70, -1.7)] {
        m.apply(v(x, 0., z), yaw(turn), armchair);
    }
    // Umbrellas clear of the (10, 9) corner column, and a morning paper outside 302.
    let c = v(10.72, 0., 8.36);
    solid(m, c + V::Y * 0.3, v(0.3, 0.6, 0.3));
    m.turn(
        COPPER,
        c,
        24,
        &[
            (0., 0.02),
            (0.11, 0.),
            (0.12, 0.02),
            (0.105, 0.28),
            (0.13, 0.54),
            (0.136, 0.55),
            (0.12, 0.53),
            (0.095, 0.28),
            (0., 0.05),
        ],
    );
    for (i, f) in [WOOL, RED, PATENT].into_iter().enumerate() {
        let d = radial(i as f32 * 2.2) * 0.075;
        let (a, b) = (c + d * 0.3 + V::Y * 0.05, c + d * 1.5 + V::Y * 0.80);
        m.tube(f, 9, 14, |t| (a.lerp(b, t), 0.010 + 0.022 * (t * PI).sin()));
        m.arc(
            DARK_OAK,
            [
                b,
                b + v(0., 0.12, 0.),
                b + v(0.07, 0.13, 0.),
                b + v(0.065, 0.05, 0.),
            ],
            0.010,
            0.010,
            10,
        );
    }
    // Morning paper tucked directly outside Suite 302's south jamb.
    m.apply(v(23.34, 0.004, -1.08), yaw(0.18), |m| {
        for i in 0..5 {
            m.block(
                PAPER,
                v(0.004 * i as f32, 0.003 + 0.005 * i as f32, 0.),
                v(0.30, 0.0045, 0.40),
                0.002,
            );
        }
        page(m, v(0.016, 0.027, 0.), 0.29, 0.39, 0., 21);
    });
}

fn soiree(m: &mut Model) {
    let mut rng = Random::new(1889);
    // Guest book, open at a page with one name struck out.
    m.apply(v(5.14, 0., 8.79), yaw(PI), |m| {
        solid(m, v(0., 0.42, 0.22), v(1.24, 0.84, 0.42));
        m.block(
            surface("stone", 0xc9bfae, 19, 0),
            v(0., 0.835, 0.22),
            v(1.26, 0.032, 0.44),
            0.009,
        );
        m.block(GOLD, v(0., 0.762, 0.22), v(1.16, 0.10, 0.38), 0.010);
        for x in [-0.52, 0.52] {
            for z in [0.06, 0.38] {
                m.turn(
                    GOLD,
                    v(x, 0., z),
                    14,
                    &[
                        (0., 0.),
                        (0.022, 0.),
                        (0.028, 0.03),
                        (0.014, 0.06),
                        (0.020, 0.30),
                        (0.030, 0.62),
                        (0.020, 0.66),
                        (0.036, 0.71),
                        (0., 0.71),
                    ],
                );
            }
            // Side tie rails anchor the arched center stretcher to the legs.
            m.rod(GOLD, v(x, 0.2, 0.06), v(x, 0.2, 0.38), 0.011, 0.011, 10);
        }
        m.arc(
            GOLD,
            [
                v(-0.5, 0.2, 0.22),
                v(-0.2, 0.34, 0.22),
                v(0.2, 0.34, 0.22),
                v(0.5, 0.2, 0.22),
            ],
            0.012,
            0.012,
            20,
        );
        let top = 0.852;
        m.block(
            HIDE,
            v(0.02, top + 0.012, 0.25),
            v(0.50, 0.024, 0.33),
            0.006,
        );
        for s in [-1., 1.] {
            m.grid(PAPER, 8, 2, false, |u, t| {
                let x = if s > 0. { u } else { 1. - u };
                v(
                    0.02 + s * (0.004 + 0.225 * x),
                    top + 0.026 + 0.022 * (x * PI).sin() * (1. - x),
                    0.25 + (0.5 - t) * 0.29,
                )
            });
            for i in 0..11 {
                let long = rng.span(0.07, 0.17);
                let z = 0.13 + i as f32 * 0.022;
                m.block(
                    PRINT,
                    v(0.02 + s * 0.12 - 0.02, top + 0.0425, z),
                    v(long, 0.0006, 0.003),
                    0.,
                );
            }
        }
        m.block(
            RED,
            v(0.12, top + 0.0435, 0.218),
            v(0.15, 0.0006, 0.003),
            0.,
        );
        m.rod(
            PATENT,
            v(0.24, top + 0.05, 0.30),
            v(0.16, top + 0.045, 0.19),
            0.006,
            0.003,
            9,
        );
        // Gloves taken off to sign, a dish of sugared almonds, a tired flute.
        for i in 0..2 {
            m.apply(
                v(0.44, top + 0.004 + 0.012 * i as f32, 0.24),
                yaw(0.5 - 0.5 * i as f32),
                |m| {
                    m.block(CHINA, v(0., 0.006, 0.05), v(0.07, 0.011, 0.13), 0.005);
                    for k in 0..4 {
                        let x = (k as f32 - 1.5) * 0.017;
                        m.rod(
                            CHINA,
                            v(x, 0.006, -0.01),
                            v(x * 1.35, 0.006, -0.085),
                            0.008,
                            0.006,
                            8,
                        );
                    }
                    m.rod(
                        CHINA,
                        v(0.032, 0.006, 0.04),
                        v(0.066, 0.006, -0.01),
                        0.009,
                        0.006,
                        8,
                    );
                },
            );
        }
        m.turn(
            TIN,
            v(-0.42, top, 0.26),
            26,
            &[
                (0., 0.),
                (0.04, 0.),
                (0.03, 0.02),
                (0.085, 0.045),
                (0.088, 0.05),
                (0.03, 0.028),
                (0., 0.026),
            ],
        );
        for i in 0..24 {
            let p = v(-0.42, top + 0.038 + 0.006 * (i % 3) as f32, 0.26)
                + radial(i as f32 * 2.4) * (0.012 * (i as f32).sqrt());
            let f = [CHINA, SATIN, surface("wax", 0xb9cfa8, 47, 0)][i % 3];
            m.oval(f, p, v(0.011, 0.007, 0.007), 7);
        }
        glass(m, v(-0.24, top, 0.12), false);
        glass(m, v(-0.17, top, 0.30), true);
    });
    // Coats of everyone who came in from the cold.
    m.apply(v(-5.14, 0., 8.42), yaw(PI), |m| {
        solid(m, v(0., 0.85, 0.), v(1.72, 1.7, 0.42));
        for s in [-1., 1.] {
            m.rod(
                GOLD,
                v(0.82 * s, 0.05, 0.),
                v(0.82 * s, 1.72, 0.),
                0.016,
                0.016,
                12,
            );
            m.rod(
                GOLD,
                v(0.82 * s, 0.05, -0.22),
                v(0.82 * s, 0.05, 0.22),
                0.014,
                0.014,
                10,
            );
            m.oval(GOLD, v(0.82 * s, 1.75, 0.), v(0.028, 0.034, 0.028), 12);
        }
        m.rod(
            GOLD,
            v(-0.82, 1.68, 0.),
            v(0.82, 1.68, 0.),
            0.014,
            0.014,
            12,
        );
        let coats = [
            WOOL,
            CAMEL,
            PATENT,
            surface("velvet", 0x5a2436, 80, 0),
            WOOL,
            surface("velvet", 0x8f8a80, 92, 0),
            WOOL,
        ];
        for (i, f) in coats.into_iter().enumerate() {
            let x = -0.66 + i as f32 * 0.205 + rng.span(-0.02, 0.02);
            coat(
                m,
                f,
                v(x, 1.69, 0.),
                HALF_PI + rng.span(-0.22, 0.22),
                rng.span(0.82, 1.08),
            );
        }
        // A top hat and a scarf that slid to the floor.
        m.turn(
            PATENT,
            v(0.62, 0.06, 0.02),
            30,
            &[
                (0.075, 0.),
                (0.14, 0.004),
                (0.142, 0.010),
                (0.082, 0.012),
                (0.078, 0.13),
                (0.084, 0.145),
                (0., 0.148),
            ],
        );
        m.grid(surface("silk", 0xd8cfc0, 52, 0), 26, 5, false, |u, t| {
            v(
                -0.5 + 0.62 * u + 0.05 * (u * 9.).sin(),
                0.006 + 0.022 * ((u * 21.).sin() * (t * 4.).cos()).abs(),
                0.25 + 0.14 * (t - 0.5) + 0.07 * (u * 6.).sin(),
            )
        });
    });
    // Champagne, on a trolley parked in the corner.
    m.apply(v(8.35, 0., -7.36), yaw(-0.16), |m| {
        solid(m, v(0., 0.42, 0.), v(0.92, 0.84, 0.52));
        for (x, z) in [(-0.42, 0.22), (0.42, 0.22), (-0.42, -0.22), (0.42, -0.22)] {
            m.rod(GOLD, v(x, 0.06, z), v(x, 0.92, z), 0.011, 0.011, 9);
            m.apply(v(x, 0.05, z), Quat::from_rotation_z(HALF_PI), |m| {
                m.disc(RUBBER, V::ZERO, 0.05, 0.022, 18)
            });
        }
        for y in [0.30, 0.80] {
            m.block(DARK_OAK, v(0., y, 0.), v(0.90, 0.020, 0.50), 0.006);
            for s in [-1., 1.] {
                m.rod(
                    GOLD,
                    v(-0.42, y + 0.06, 0.24 * s),
                    v(0.42, y + 0.06, 0.24 * s),
                    0.006,
                    0.006,
                    8,
                );
            }
        }
        let c = v(-0.18, 0.81, 0.);
        m.turn(
            STEEL,
            c,
            32,
            &[
                (0., 0.),
                (0.085, 0.),
                (0.11, 0.17),
                (0.125, 0.20),
                (0.118, 0.198),
                (0.10, 0.16),
                (0., 0.15),
            ],
        );
        for i in 0..18 {
            let p = c + radial(i as f32 * 2.4) * (0.022 * (i as f32).sqrt()) + V::Y * 0.165;
            m.apply(p, yaw(i as f32), |m| {
                m.block(GLASS, V::ZERO, V::splat(0.034), 0.006)
            });
        }
        for (a, lean) in [(0.4, 0.34), (2.7, 0.42)] {
            m.apply(c + V::Y * 0.05, yaw(a) * Quat::from_rotation_z(lean), |m| {
                bottle(m, V::ZERO, 0)
            });
        }
        // Service towel draped over the front lip of the bucket, clear above the shelf.
        m.grid(CLOTH, 14, 14, false, |u, t| {
            let a = (0.5 - u) * 1.15;
            let (sa, ca) = a.sin_cos();
            let fold = 0.005 * (u * 18.).sin() * (1. - (2. * t - 1.).powi(4));
            let (r, y) = if t < 0.35 {
                let s = t / 0.35;
                (0.112 + 0.018 * s, 0.935 + 0.082 * s)
            } else {
                let s = (t - 0.35) / 0.65;
                (0.130 + 0.009 * s + fold, 1.017 - 0.175 * s)
            };
            v(c.x + sa * r, y, c.z + ca * r)
        });
        for i in 0..7 {
            let c = v(
                0.10 + (i % 4) as f32 * 0.085,
                0.81,
                -0.12 + (i / 4) as f32 * 0.11,
            );
            glass(m, c, i % 3 == 1);
        }
        for i in 0..5 {
            m.apply(
                v(-0.30 + i as f32 * 0.13, 0.352, 0.02),
                Quat::from_rotation_x(HALF_PI),
                |m| bottle(m, V::Y * -0.15, i),
            );
        }
        for _ in 0..4 {
            let p = v(rng.span(-0.6, 0.7), 0.011, rng.span(0.32, 0.7));
            m.apply(
                p,
                yaw(rng.span(0., 6.)) * Quat::from_rotation_z(HALF_PI),
                |m| {
                    m.turn(
                        surface("wax", 0xb58a57, 88, 0),
                        V::ZERO,
                        10,
                        &[
                            (0., -0.014),
                            (0.010, -0.014),
                            (0.009, 0.002),
                            (0.013, 0.006),
                            (0.012, 0.016),
                            (0., 0.018),
                        ],
                    );
                },
            );
        }
    });
    // The decorators' ladder never got further than the curtain.
    m.apply(v(4.92, 0., -7.345), Quat::from_rotation_x(-0.135), |m| {
        solid(m, v(0., 0.6, 0.), v(0.46, 1.2, 0.10));
        for s in [-1., 1.] {
            m.block(OAK, v(0.20 * s, 1.72, 0.), v(0.028, 3.44, 0.062), 0.006);
        }
        for i in 0..11 {
            let y = 0.24 + i as f32 * 0.30;
            m.rod(OAK, v(-0.20, y, 0.), v(0.20, y, 0.), 0.015, 0.015, 9);
        }
        for i in 0..4 {
            let c = v(-0.06 + i as f32 * 0.012, 0.26 + 0.02 * i as f32, 0.05);
            m.apply(c, Quat::from_rotation_x(HALF_PI - 0.2), |m| {
                m.ring(CORD, V::ZERO, 0.085, 0.006, 26)
            });
        }
    });
    // A gust from the terrace took the second violin's part.
    for i in 0..9 {
        let p = v(
            -4.05 + rng.span(-0.62, 0.9),
            0.002 + 0.0012 * i as f32,
            -3.35 + rng.span(-0.7, 0.55),
        );
        let turn = rng.span(-1.6, 1.6);
        page(m, p, 0.22, 0.30, turn, 0);
        m.apply(p, yaw(turn), |m| {
            for line in 0..6 {
                let z = -0.115 + line as f32 * 0.046;
                for k in 0..3 {
                    m.block(
                        PRINT,
                        v(0., 0.0022, z + k as f32 * 0.005),
                        v(0.18, 0.0003, 0.0008),
                        0.,
                    );
                }
                for k in 0..9 {
                    let x = -0.08 + k as f32 * 0.019;
                    let up = 0.004 * ((k * 7 + line * 3 + i) % 4) as f32;
                    m.block(PRINT, v(x, 0.0025, z + up), v(0.005, 0.0004, 0.004), 0.);
                }
            }
        });
    }
    // One slipper under the edge of the cloth. She is not coming back for it.
    shoe(m, SATIN, v(-4.92, 0., 4.62), 0.9, 0.075);
    m.apply(
        v(-4.66, 0.027, 4.90),
        yaw(2.2) * Quat::from_rotation_z(1.32),
        |m| shoe(m, SATIN, V::ZERO, 0., 0.075),
    );
    // A place card torn across, and the halves dropped apart.
    for (x, z, turn, side) in [(4.71, 4.28, 0.4, -1.), (4.88, 4.13, -0.5, 1.)] {
        m.apply(v(x, 0.002, z), yaw(turn), |m| {
            m.grid(PAPER, 8, 1, false, |u, t| {
                let rip = 0.006 * (u * 41.).sin() + 0.003 * (u * 97.).cos();
                let z = if t > 0.5 { rip } else { 0.040 * side };
                let (x, z) = (
                    (u - 0.5) * 0.10,
                    if side < 0. { -0.040 + (z + 0.040) } else { z },
                );
                v(x * -side, 0.003 + 0.004 * (u * 5.).sin().abs(), z)
            });
            m.block(
                PRINT,
                v(0., 0.0085, 0.018 * side),
                v(0.055, 0.0004, 0.005),
                0.,
            );
            m.rod(
                GOLD,
                v(-0.05, 0.008, 0.036 * side),
                v(0.05, 0.008, 0.036 * side),
                0.0008,
                0.0008,
                4,
            );
        });
    }
    // Glasses end up on whatever is flat. The dado rail is just wide enough.
    for (i, (s, z)) in [
        (-1., -5.42),
        (-1., -3.35),
        (1., -6.32),
        (1., 5.25),
        (1., 5.45),
        (-1., 7.38),
    ]
    .into_iter()
    .enumerate()
    {
        glass(m, v(9.808 * s, 1.0525, z), i % 2 == 0);
    }
    glass(m, v(-8.42, 0., 3.02), true);
    m.apply(
        v(4.62, 0.036, -2.60),
        yaw(0.7) * Quat::from_rotation_z(HALF_PI - 0.1),
        |m| drink(m, false),
    );
    m.grid(CLOTH, 16, 14, false, |u, t| {
        let h = 0.045 * ((u * 8. + t).sin() * (t * 6.).cos()).abs() * (1. - (2. * u - 1.).powi(4));
        v(
            8.62 + 0.42 * (u - 0.5) + 0.05 * (t * 7.).sin(),
            0.003 + h,
            -2.72 - 0.38 * (t - 0.5) + 0.04 * (u * 8.).cos(),
        )
    });
    // Power for the photographer, taped where people cross it.
    let run = |t: f32| {
        let p = bezier(
            [
                v(7.86, 0.009, 1.16),
                v(8.9, 0.009, 1.8),
                v(8.2, 0.009, 2.7),
                v(9.74, 0.009, 3.25),
            ],
            t,
        );
        p + v(0.05 * (t * 19.).sin(), 0., 0.04 * (t * 13.).cos())
    };
    m.tube(RUBBER, 7, 70, |t| (run(t), 0.0065));
    for t in [0.24, 0.52, 0.80] {
        let d = run(t + 0.01) - run(t);
        sheet(
            m,
            SLATE,
            run(t) + V::Y * 0.005,
            v(0.055, 0.004, 0.24),
            d.x.atan2(d.z) + HALF_PI,
        );
    }
    m.block(CREAM, v(9.829, 0.40, 3.25), v(0.022, 0.12, 0.08), 0.006);
    m.arc(
        RUBBER,
        [
            v(9.74, 0.009, 3.25),
            v(9.81, 0.02, 3.25),
            v(9.78, 0.25, 3.25),
            v(9.815, 0.38, 3.25),
        ],
        0.0065,
        0.0065,
        14,
    );
}

/// Dry leaves the wind has sorted into the corners of the terrace.
fn litter(m: &mut Model) {
    let mut rng = Random::new(77);
    let tones = [0x7a4a22, 0x9a6a2c, 0x5a3420, 0x86331f].map(|c| surface("paper", c, 74, 0));
    let drifts = [
        (-23.2, -16.3, 0.7, 34),
        (23.2, -16.2, 0.7, 34),
        (-15.0, -15.3, 0.9, 20),
        (-9.0, -15.2, 0.9, 18),
        (4.0, -15.3, 0.9, 20),
        (15.0, -15.2, 0.9, 20),
        (-9.6, -8.5, 1.1, 26),
        (-4.2, -8.5, 0.6, 20),
        (5.4, -8.5, 1.0, 26),
        (12.4, -8.5, 1.1, 24),
        (23.1, -8.6, 0.6, 16),
        (3.6, -11.4, 1.3, 14),
        (0., -12.6, 5.5, 44),
        (-13., -12.4, 5.5, 40),
        (15., -12.3, 5.0, 34),
    ];
    for (x, z, reach, count) in drifts {
        for _ in 0..count {
            let r = reach * rng.unit().powf(0.8);
            let p = v(x, 0., z) + radial(rng.span(0., TAU)) * r * v(1.5, 0., 0.42);
            if p.z > -8.24 || p.z < -16.7 || p.x.abs() > 23.7 {
                continue;
            }
            let long = rng.span(0.026, 0.055);
            let curl = rng.span(0.15, 0.75);
            let twist = rng.span(-0.4, 0.4);
            let f = tones[(rng.unit() * 3.99) as usize];
            m.apply(p + V::Y * 0.003, yaw(rng.span(0., TAU)), |m| {
                m.grid(f, 4, 5, false, |u, t| {
                    let s = 2. * u - 1.;
                    let w = 0.46
                        * (PI * (0.06 + 0.92 * t)).sin().max(0.).powf(0.7)
                        * (1. + 0.12 * (t * 25.).cos());
                    let y = curl * (0.55 * (t - 0.5).powi(2) + 0.35 * s * s * w)
                        + twist * s * (t - 0.5) * 0.3;
                    v(s * w * long, y.max(0.) * long * 1.6, (0.5 - t) * 2. * long)
                });
            });
        }
    }
}
