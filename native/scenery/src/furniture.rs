use crate::candles::taper;
use crate::model::*;
const WOOD: Finish = surface("walnut", 0x734331, 33, 16);
const NAPERY: Finish = surface("linen", 0xeddcc5, 82, 0);
const DISH: Finish = surface("porcelain", 0xfff1e6, 17, 3);
const WINE: Finish = surface("wine", 0x8c132e, 15, 2).alpha(87);
const PIPING: Finish = surface("silk", 0xdcae7b, 47, 12);
fn velvet(seed: u32) -> Finish {
    surface(
        "velvet",
        [0x902443, 0x2f5368, 0x633851, 0x285659, 0x752340, 0xa56d58][seed as usize % 6],
        66,
        0,
    )
}
pub(crate) fn chair(m: &mut Model, seed: u32, shape: Form) {
    let textile = velvet(seed);
    let tall = shape.height;
    m.solid(v(0., 0.235, 0.), v(shape.width, 0.47, shape.depth));
    m.solid(v(0., 0.71, -0.215), v(0.455, tall - 0.47, 0.08));
    for side in [-1., 1.] {
        for face in [-1., 1.] {
            let p = v(0.213 * side, 0., 0.212 * face);
            let q = v(0.185 * side, 0.416, 0.174 * face);
            let bend = if face > 0. { 0.029 } else { -0.018 };
            let curve = [
                p,
                p + v(-0.04 * side, 0.16, -0.06 * face),
                q + v(0.02 * side, -0.128, bend),
                q,
            ];
            m.tube(WOOD, 10, 17, |t| {
                let r = 0.013 + t * 0.012 + 0.008 * (-(t - 0.84).powi(2) * 180.).exp();
                (bezier(curve, t), r)
            });
            m.rod(GOLD, p, p.lerp(curve[1], 0.29), 0.012, 0.016, 9);
            m.ring(GOLD, bezier(curve, 0.765), 0.025, 0.0037, 10);
            m.ring(GOLD, bezier(curve, 0.895), 0.03, 0.004, 10);
        }
        m.arc(
            WOOD,
            [
                v(0.188 * side, 0.39, -0.176),
                v(0.188 * side, 0.575, -0.196),
                v(0.13 * side, tall - 0.406, -0.211),
                v(0.176 * side, tall - 0.31, -0.223),
            ],
            0.019,
            0.015,
            10,
        );
    }
    let seat = |a: f32, r: f32| {
        let (s, c) = a.sin_cos();
        v(
            0.245 * round(s, 0.52) * (1. + 0.065 * c),
            0.,
            0.239 * round(c, 0.53),
        ) * r
    };
    m.grid(WOOD, 32, 4, true, |u, t| {
        seat(TAU * u, 0.965 + 0.032 * (t * PI).sin()) + V::Y * (0.364 + 0.055 * t)
    });
    m.grid(textile, 36, 12, true, |u, t| {
        let a = (t - 0.5) * PI;
        seat(TAU * u, a.cos().max(0.).powf(0.4)) + V::Y * (0.438 + round(a.sin(), 0.6) * 0.039)
    });
    for y in [0.373, 0.404, 0.44] {
        m.tube(if y > 0.42 { PIPING } else { GOLD }, 6, 36, |t| {
            (seat(TAU * t, 1.) + V::Y * y, 0.003)
        });
    }
    // Upholstered medallion, canted to match the lumbar curve.
    let z = -0.231;
    let o = v(0., tall - 0.234, z);
    let frame = |a: f32| {
        v(
            0.195 * a.cos(),
            0.215 * a.sin(),
            -0.021 * a.sin() + 0.028 * a.cos().powi(2),
        )
    };
    m.tube(WOOD, 10, 46, |t| (o + frame(t * TAU), 0.024));
    for (s, r) in [(1.06, 0.004), (0.94, 0.0038)] {
        m.tube(GOLD, 6, 46, |t| (o + frame(t * TAU) * s + V::Z * 0.017, r));
    }
    m.grid(textile, 44, 20, true, |u, t| {
        let a = (t - 0.5) * PI;
        let mut p = frame(u * TAU) * a.cos().abs().powf(0.56) * 0.942;
        let fold = (p.x * 45. + p.y * 32.).cos() + (p.x * 45. - p.y * 32.).cos();
        p.z = -0.096 * p.y
            + 0.75 * p.x * p.x
            + round(a.sin(), 0.6) * (0.033 - 0.0035 * fold.max(0.).powi(3));
        o + p
    });
    for i in -1..=1 {
        for j in -1..=1 {
            let x = i as f32 * PI / 45.;
            let y = j as f32 * PI / 32.;
            if (i + j) % 2 == 0 {
                m.oval(
                    PIPING,
                    o + v(x, y, 0.016 - 0.096 * y + 0.75 * x * x),
                    v(0.008, 0.006, 0.007),
                    7,
                );
            }
        }
    }
}

fn drink(m: &mut Model, c: V, wine: bool) {
    m.turn(
        GLASS,
        c,
        15,
        &[
            (0., 0.),
            (0.035, 0.001),
            (0.035, 0.003),
            (0.009, 0.006),
            (0.003, 0.013),
            (0.003, 0.086),
            (0.012, 0.098),
            (0.035, 0.112),
            (0.041, 0.135),
            (0.039, 0.155),
            (0.032, 0.183),
        ],
    );
    m.ring(IVORY, c + V::Y * 0.183, 0.032, 0.0013, 14);
    m.ring(STEEL, c + V::Y * 0.002, 0.033, 0.0014, 13);
    if wine {
        m.turn(
            WINE,
            c,
            14,
            &[
                (0., 0.097),
                (0.031, 0.112),
                (0.039, 0.133),
                (0.039, 0.139),
                (0., 0.139),
            ],
        );
    }
}
fn setting(m: &mut Model, seed: u32) {
    let c = V::Z * 0.905;
    m.turn(
        GOLD,
        c,
        32,
        &[
            (0., 0.001),
            (0.116, 0.001),
            (0.173, 0.012),
            (0.177, 0.019),
            (0.172, 0.021),
            (0., 0.006),
        ],
    );
    m.turn(
        DISH,
        c,
        36,
        &[
            (0., 0.013),
            (0.098, 0.013),
            (0.155, 0.024),
            (0.155, 0.03),
            (0.142, 0.033),
            (0.102, 0.02),
            (0., 0.02),
        ],
    );
    for r in [0.145, 0.151] {
        m.ring(GOLD, c + V::Y * 0.032, r, 0.0015, 32);
    }
    if m.distant {
        return;
    }
    for side in [-1., 1.] {
        let cut = c + V::X * 0.202 * side;
        m.block(
            STEEL,
            cut + v(0., 0.006, 0.044),
            v(0.016, 0.012, 0.118),
            0.004,
        );
        m.ring(GOLD, cut + v(0., 0.011, 0.085), 0.005, 0.0014, 8);
        if side < 0. {
            m.block(
                STEEL,
                cut + v(-0.004, 0.006, -0.058),
                v(0.021, 0.006, 0.105),
                0.002,
            );
        } else {
            m.block(
                STEEL,
                cut + v(0., 0.007, -0.036),
                v(0.026, 0.007, 0.05),
                0.003,
            );
            for i in 0..4 {
                let x = (i as f32 - 1.5) * 0.0073;
                m.rod(
                    STEEL,
                    cut + v(x, 0.007, -0.057),
                    cut + v(x, 0.013, -0.102),
                    0.0027,
                    0.0008,
                    5,
                );
            }
        }
    }
    drink(m, c + v(-0.17, 0., -0.205), seed.is_multiple_of(3));
    m.apply(c + V::Y * 0.035, Quat::from_rotation_y(0.41), |m| {
        for i in 0..3 {
            m.block(
                if seed.is_multiple_of(2) {
                    velvet(0)
                } else {
                    NAPERY
                },
                v(0., 0.008 + i as f32 * 0.007, 0.),
                v(0.085, 0.01, 0.219 - i as f32 * 0.013),
                0.004,
            );
        }
        m.apply(V::Y * 0.018, Quat::from_rotation_x(HALF_PI), |m| {
            m.ring(GOLD, V::ZERO, 0.041, 0.005, 14)
        });
    });
}

pub(crate) fn flower(m: &mut Model, p: V, size: f32, seed: u32) {
    let shade = [0xf6c0b7, 0xd68684, 0xffe8cf, 0xbc4258, 0xf6c7b7, 0xffeddc][seed as usize % 6];
    let petal = surface("petal", shade, 56, 0);
    for j in 0..12 {
        if m.distant && j % 2 == 0 {
            continue;
        }
        let f = j as f32 / 12.;
        let a = j as f32 * 2.39996 + seed as f32;
        m.grid(petal, 4, 3, false, |u, t| {
            let s = u * 2. - 1.;
            let r = (0.16 + 0.84 * f) * (0.27 + t * (0.49 + 0.38 * t) - 0.21 * s * s);
            let height = t * (1.16 - 0.63 * f) + 0.072 * s * s + 0.032 * (9. * s).cos() * t * t;
            p + (radial(a + s * (0.74 + 0.34 * t)) * r + V::Y * height) * size
        });
    }
}
pub(crate) fn table(m: &mut Model, seed: u32, f: Form) {
    let top = f.height;
    let r = f.width / 2.;
    m.solid(v(0., top * 0.5, 0.), v(f.width, top, f.depth));
    let phase = f.variation * TAU;
    let hem = |u: f32, t: f32| {
        let a = TAU * u;
        let k = a * 28. + phase + (0.31 * (a * 3. + t * 2.).cos());
        let fold = k.cos() * 0.038 + (2. * k).cos() * 0.013 + 0.017 * (a * 9.).sin();
        radial(a) * (r - 0.023 + (1. - t).powf(0.7) * (0.032 + fold))
            + V::Y * mix(0.037 + fold * 0.38, top - 0.014, t)
    };
    m.grid(NAPERY, 224, 10, true, hem);
    m.turn(
        NAPERY,
        V::Y * top,
        128,
        &[
            (r - 0.023, -0.015),
            (r - 0.026, -0.005),
            (r - 0.033, 0.),
            (r - 0.055, 0.),
            (0., 0.),
        ],
    );
    for y in [0.036, 0.058] {
        m.grid(PIPING, 224, 1, true, |u, t| {
            hem(u, y + 0.011 * t) + radial(TAU * u) * 0.0015
        });
    }
    for i in 0..f.repeat {
        m.apply(
            V::Y * top,
            Quat::from_rotation_y(i as f32 * TAU / f.repeat as f32),
            |m| setting(m, seed.wrapping_add(i as u32)),
        );
    }
    let c = V::Y * top;
    for i in 0..4 {
        let p = c + radial(i as f32 * HALF_PI + PI / 4.) * 0.443;
        m.turn(
            GOLD,
            p,
            17,
            &[
                (0., 0.),
                (0.069, 0.),
                (0.067, 0.009),
                (0.048, 0.016),
                (0.044, 0.026),
                (0., 0.021),
            ],
        );
        taper(
            m,
            p + V::Y * 0.02,
            0.04,
            0.155 + 0.023 * (i % 2) as f32,
            i,
            true,
        );
        m.turn(GLASS, p, 18, &[(0.055, 0.014), (0.055, 0.226)]);
        m.ring(GOLD, p + V::Y * 0.226, 0.055, 0.002, 16);
    }
    m.turn(
        BRONZE,
        c,
        26,
        &[
            (0., 0.),
            (0.137, 0.),
            (0.131, 0.013),
            (0.06, 0.044),
            (0.04, 0.115),
            (0.131, 0.142),
            (0.162, 0.19),
            (0.153, 0.23),
            (0.17, 0.24),
            (0., 0.219),
        ],
    );
    for y in [0.017, 0.24] {
        m.ring(
            GOLD,
            c + V::Y * y,
            if y < 0.2 { 0.119 } else { 0.17 },
            0.006,
            32,
        );
    }
    let mut rng = Random::new(seed);
    for j in 0..28 {
        let a = j as f32 * 2.399963;
        let dir = radial(a);
        let s = 0.24 * (j as f32 / 28.).sqrt();
        let q = c + dir * s + V::Y * (0.428 - 2.71 * s * s);
        m.rod(
            surface("leaf", 0x334b2c, 51, 0),
            c + V::Y * 0.169,
            q,
            0.014,
            0.009,
            6,
        );
        m.apply(
            q,
            Quat::from_rotation_y(a) * Quat::from_rotation_x(s * 4.7),
            |m| flower(m, V::ZERO, rng.span(0.056, 0.089), j + seed % 64),
        );
    }
}
