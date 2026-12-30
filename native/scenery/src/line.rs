//! Sleeper train and platform furniture. The body rests on the rail head,
//! 1.09 m below the platform. Local +Z is the direction of travel.
use crate::model::*;
const GASKET: Finish = surface("tyre", 0x191a22, 82, 4);
const STEEL_DARK: Finish = surface("steel", 0x45444c, 43, 67);
const LIGHT: Finish = surface("headlamp", 0xffebc8, 28, 7).lit(37);
const CAB: Finish = surface("auto glass", 0x172738, 14, 52);
const BOTTLE: Finish = surface("auto glass", 0x4f7671, 16, 41).alpha(37);
const MIRROR: Finish = surface("steel", 0xc5b59e, 27, 87);
const SHADE: Finish = surface("velvet", 0x722e34, 67, 6);
const LAMP: Finish = surface("opal", 0xffb474, 52, 1).lit(13);
const WOOD: Finish = surface("oak", 0x875236, 43, 6);
const SEA: Finish = surface("enamel", 0x274d4a, 32, 49);

fn carbody(m: &mut Model, paint: Finish, profile: &[(f32, f32, f32, f32)]) {
    m.grid(paint, 96, profile.len() - 1, true, |u, t| {
        let (y, w, len, end) = profile[(t * (profile.len() - 1) as f32).round() as usize];
        let a = TAU * u;
        let (s, c) = a.sin_cos();
        v(round(s, 0.36) * w, y, round(c, 0.36) * len + end)
    });
}
fn bogie(m: &mut Model, z: f32) {
    let mut rim = |p: V| {
        m.apply(p, Quat::from_rotation_z(-HALF_PI), |m| {
            m.turn(
                STEEL_DARK,
                V::ZERO,
                32,
                &[
                    (0., -0.106),
                    (0.421, -0.106),
                    (0.436, -0.081),
                    (0.411, -0.065),
                    (0.411, 0.073),
                    (0.38, 0.088),
                    (0.313, 0.082),
                    (0.269, 0.036),
                    (0.131, 0.036),
                    (0.114, 0.093),
                    (0., 0.093),
                ],
            );
            m.ring(MIRROR, V::Y * 0.071, 0.409, 0.009, 22);
            m.disc(INK, V::Y * 0.118, 0.132, 0.075, 16);
        })
    };
    for x in [-0.753, 0.753] {
        for d in [-0.97, 0.97] {
            rim(v(x, 0.436, z + d));
        }
    }
    // Truss and paired springs connect the axles to the frame.
    m.block(STEEL_DARK, v(0., 0.771, z), v(1.49, 0.19, 2.61), 0.01);
    for d in [-0.97, 0.97] {
        m.rod(
            STEEL_DARK,
            v(-1.02, 0.436, z + d),
            v(1.02, 0.436, z + d),
            0.09,
            0.09,
            14,
        );
    }
    for s in [-1., 1.] {
        let x = s * 0.98;
        m.block(INK, v(x, 0.436, z), v(0.159, 0.22, 2.245), 0.034);
        for d in [-0.97, 0.97] {
            m.block(STEEL_DARK, v(x, 0.48, z + d), v(0.254, 0.361, 0.303), 0.032);
            m.tube(STEEL_DARK, 5, if m.distant { 18 } else { 44 }, |t| {
                (
                    v(x, 0.554 + t * 0.275, z + d * 0.611) + radial(t * TAU * 5.) * 0.082,
                    0.019,
                )
            });
        }
    }
}
fn detail_window(m: &mut Model, luminous: bool, panel: Finish) {
    let w = 1.283;
    for (z, ww, hh, mat) in [
        (0.0, w, 1.056, MIRROR),
        (0.013, w - 0.048, 1.012, GASKET),
        (0.019, w - 0.10, 0.942, if luminous { panel } else { CAB }),
    ] {
        m.block(mat, v(0., 0., z), v(ww, hh, 0.047), 0.019);
    }
    if luminous {
        for s in [-1., 1.] {
            m.grid(SHADE, 14, 9, false, |x, t| {
                let flare = 0.132 + 0.111 * (t * PI * 0.95).cos().powi(2);
                v(
                    (0.575 - flare * (1. - x)) * s,
                    0.9 * (t - 0.5),
                    0.053 + 0.012 * (x * 18.5).cos(),
                )
            });
            m.rod(
                GOLD,
                v(0.453 * s, -0.08, 0.078),
                v(s * 0.573, -0.075, 0.078),
                0.009,
                0.008,
                5,
            );
        }
        m.block(SHADE, v(0., -0.34, 0.049), v(1.12, 0.21, 0.059), 0.025);
        m.rod(
            GOLD,
            v(0.17, -0.34, 0.083),
            v(0.17, 0.014, 0.083),
            0.008,
            0.008,
            6,
        );
        m.turn(
            LAMP,
            v(0.17, 0., 0.077),
            9,
            &[(0.128, -0.066), (0.091, 0.093), (0., 0.097)],
        );
        m.block(BOTTLE, v(0., 0., 0.215), v(w - 0.11, 0.937, 0.007), 0.003);
    }
    m.block(
        MIRROR,
        v(0., 0.288, 0.096),
        v(w - 0.07, 0.025, 0.035),
        0.005,
    );
}
fn headlight(m: &mut Model, pos: V, scale: f32) {
    m.apply(pos, Quat::from_rotation_x(HALF_PI), |m| {
        m.disc(GASKET, V::ZERO, 0.151 * scale, 0.146 * scale, 24);
        m.disc(
            BRONZE,
            V::Y * 0.085 * scale,
            0.145 * scale,
            0.06 * scale,
            24,
        );
        m.ring(
            STEEL,
            V::Y * 0.119 * scale,
            0.131 * scale,
            0.014 * scale,
            24,
        );
        m.oval(
            LIGHT,
            V::Y * 0.119 * scale,
            v(0.117, 0.019, 0.117) * scale,
            18,
        );
    })
}

pub(crate) fn train(m: &mut Model, seed: u32, f: Form) {
    let enamel = surface(
        "enamel",
        [0x194944, 0x263755, 0x622635][seed as usize % 3],
        24,
        48,
    );
    let color = surface("linen", 0xb07642, 49, 4).lit(5);
    let n = f.repeat;
    let mut rng = Random::new(seed);
    m.solid(v(0., 1.98, -0.21), v(2.898, 3.86, 16.32));
    m.solid(v(0., 1.78, 8.248), v(2.312, 2.95, 1.047));
    for z in [-5.75, 5.63] {
        bogie(m, z);
    }
    m.block(INK, v(0., 0.889, 0.), v(2.595, 0.286, 16.11), 0.063);
    for i in 0..5 {
        m.block(
            STEEL_DARK,
            v(0., 0.612, -3.45 + i as f32 * 1.475),
            v(2.23, 0.491, 1.399),
            0.062,
        );
    }
    // Vertical sides take flat window bays. Beyond them the windscreen,
    // belt lines and headlamps wrap around a curved end cap.
    m.block(enamel, v(0., 2.126, -0.662), v(2.926, 2.745, 14.77), 0.193);
    m.block(INK, v(0., 2.244, -8.038), v(1.581, 2.358, 0.32), 0.072);
    m.block(MIRROR, v(0., 2.151, -8.161), v(1.159, 2.11, 0.116), 0.034);
    carbody(
        m,
        STEEL_DARK,
        &[
            (3.226, 1.456, 7.824, -0.221),
            (3.496, 1.472, 7.834, -0.231),
            (3.672, 1.381, 7.791, -0.256),
            (3.865, 1.172, 7.526, -0.293),
            (3.957, 0.966, 7.423, -0.365),
            (4.03, 0.542, 7.003, -0.372),
            (4.05, 0., 6.932, -0.404),
        ],
    );
    for j in 0..5 {
        let z = -5.8 + j as f32 * 2.677;
        m.block(STEEL_DARK, v(0., 4.035, z), v(0.978, 0.19, 1.77), 0.056);
        for k in 0..8 {
            m.block(
                GASKET,
                v(0., 4.135, z - 0.676 + 0.177 * k as f32),
                v(0.752, 0.023, 0.081),
                0.011,
            );
        }
    }
    let base = 6.299;
    carbody(
        m,
        enamel,
        &[
            (0.563, 1.215, 1.192, 7.425),
            (0.688, 1.318, 1.249, 7.482),
            (1.27, 1.455, 1.311, 7.564),
            (1.979, 1.474, 1.353, 7.586),
            (2.151, 1.47, 1.33, 7.572),
            (2.296, 1.454, 1.273, 7.506),
            (3.296, 1.411, 1.071, 7.236),
            (3.479, 1.372, 1.043, 7.217),
            (3.701, 1.247, 0.996, 7.088),
            (3.889, 0.962, 0.926, 6.982),
            (3.96, 0., 0.745, 6.952),
        ],
    );
    carbody(
        m,
        CAB,
        &[
            (2.281, 1.466, 1.292, 7.523),
            (2.392, 1.47, 1.271, 7.492),
            (3.216, 1.43, 1.108, 7.256),
            (3.286, 1.416, 1.107, 7.226),
        ],
    );
    m.rod(
        enamel,
        v(0., 2.27, 8.825),
        v(0., 3.31, 8.333),
        0.044,
        0.053,
        10,
    );
    m.block(INK, v(0., 1.084, 8.763), v(1.41, 0.352, 0.328), 0.062);
    m.block(
        STEEL_DARK,
        v(0., 1.096, 8.924),
        v(0.546, 0.287, 0.247),
        0.055,
    );
    for j in 0..6 {
        let y = 1.451 + j as f32 * 0.078;
        m.block(
            MIRROR,
            v(0., y, 8.907 + j as f32 * 0.007),
            v(1.32 - j as f32 * 0.087, 0.033, 0.018),
            0.007,
        );
    }
    for s in [-1., 1.] {
        m.rod(
            enamel,
            v(1.149 * s, 2.25, 8.772),
            v(1.101 * s, 3.33, 8.286),
            0.054,
            0.062,
            9,
        );
        m.rod(
            enamel,
            v(1.46 * s, 2.26, 8.05),
            v(1.396 * s, 3.32, 7.738),
            0.057,
            0.063,
            9,
        );
        m.rod(
            GASKET,
            v(s * 0.918, 2.316, 8.822),
            v(s * 0.574, 2.723, 8.652),
            0.008,
            0.008,
            5,
        );
        m.rod(
            GASKET,
            v(s * 0.307, 2.647, 8.69),
            v(s * 1.018, 2.838, 8.57),
            0.012,
            0.012,
            5,
        );
        headlight(m, v(s * 0.905, 1.737, 8.887), 1.19);
        headlight(m, v(s * 1.178, 1.689, 8.843), 0.614);
        m.block(
            GASKET,
            v(0.899 * s, 0.864, 8.681),
            v(0.518, 0.29, 0.239),
            0.059,
        );
        for (y, h, mat) in [
            (0.818, 0.136, STEEL_DARK),
            (1.028, 0.043, GOLD),
            (1.84, 0.108, BRONZE),
            (1.92, 0.029, GOLD),
            (3.221, 0.043, GOLD),
            (3.369, 0.097, MIRROR),
        ] {
            m.block(mat, v(s * 1.468, y, -0.813), v(0.022, h, 14.285), 0.009);
            let z = if y > 3. {
                8.344 + (3.306 - y) * 0.47
            } else if y < 1.1 {
                8.771
            } else {
                8.964
            };
            let width = if y > 3. { 1.44 } else { 1.481 };
            let d = if y > 3. { 1.10 } else { 1.35 };
            m.rod(
                mat,
                v(s * 1.469, y, base),
                v(s * width, y, z - d),
                h * 0.5,
                h * 0.5,
                7,
            );
            m.tube(mat, 7, 38, |t| {
                let (a, b) = (t * HALF_PI).sin_cos();
                (
                    v(s * width * round(b, 0.36), y, z - d + d * round(a, 0.36)),
                    h * 0.51,
                )
            });
        }
        for j in 0..n {
            let z = -5.991 + j as f32 * 1.457;
            let bright = rng.unit() > 0.22;
            m.apply(
                v(s * 1.477, 2.576, z),
                Quat::from_rotation_y(HALF_PI * s),
                |m| detail_window(m, bright, color),
            );
        }
        for k in 0..6 {
            m.block(
                MIRROR,
                v(1.471 * s, 1.211 + k as f32 * 0.085, -0.928),
                v(0.014, 0.021, 11.929),
                0.005,
            );
        }
        for z in [-7.228, 5.798] {
            let p = v(1.493 * s, 2.126, z);
            m.block(GASKET, p, v(0.039, 2.239, 1.219), 0.016);
            m.block(enamel, p + V::X * (s * 0.024), v(0.047, 2.151, 1.13), 0.014);
            m.block(
                MIRROR,
                p + v(s * 0.042, 0.376, 0.),
                v(0.029, 1.019, 0.871),
                0.009,
            );
            m.block(
                CAB,
                p + v(s * 0.062, 0.376, 0.),
                v(0.026, 0.951, 0.811),
                0.01,
            );
            for k in [-1., 1.] {
                let a = p + v(0.099 * s, -0.642, 0.553 * k);
                m.rod(GOLD, a, a + V::Y * 0.628, 0.019, 0.019, 8);
                for h in [0., 0.628] {
                    m.rod(
                        GOLD,
                        a + V::Y * h,
                        a + V::Y * h - V::X * (s * 0.063),
                        0.02,
                        0.02,
                        8,
                    );
                }
            }
            for dy in [-1.139, -1.29] {
                m.block(
                    STEEL_DARK,
                    p + v(s * 0.047, dy, 0.),
                    v(0.27, 0.076, 1.167),
                    0.013,
                );
                m.block(
                    GOLD,
                    p + v(s * 0.181, dy, 0.),
                    v(0.016, 0.038, 1.154),
                    0.004,
                );
            }
        }
    }
    headlight(m, v(0., 3.554, 8.161), 0.737);
}

pub(crate) fn bench(m: &mut Model, _seed: u32, f: Form) {
    let w = f.width;
    m.solid(v(0., 0.223, 0.), v(w, 0.446, 0.579));
    m.solid(v(0., 0.655, -0.282), v(w, 0.483, 0.09));
    for s in [-1., 1.] {
        let x = s * (w / 2. - 0.148);
        for foot in [-1., 1.] {
            m.arc(
                SEA,
                [
                    v(x, 0.013, 0.273 * foot),
                    v(x, 0.221, 0.151 * foot),
                    v(x, 0.277, 0.138 * foot),
                    v(x, 0.412, 0.254 * foot),
                ],
                0.041,
                0.027,
                13,
            );
            m.disc(STEEL_DARK, v(x, 0.016, 0.273 * foot), 0.057, 0.032, 13);
            m.rod(
                GOLD,
                v(x, 0.264, 0.139 * foot),
                v(x, 0.311, 0.),
                0.009,
                0.009,
                6,
            );
        }
        m.rod(SEA, v(x, 0.39, -0.291), v(x, 0.39, 0.277), 0.032, 0.032, 9);
        m.rod(
            SEA,
            v(x, 0.386, -0.234),
            v(x, 0.919, -0.351),
            0.034,
            0.028,
            9,
        );
        m.oval(GOLD, v(x, 0.925, -0.352), V::splat(0.039), 10);
        m.arc(
            SEA,
            [
                v(x, 0.382, 0.203),
                v(x, 0.72, 0.437),
                v(x, 0.639, -0.162),
                v(x, 0.618, -0.28),
            ],
            0.022,
            0.034,
            15,
        );
    }
    m.rod(
        STEEL_DARK,
        v(-w * 0.45, 0.257, 0.),
        v(w * 0.45, 0.257, 0.),
        0.031,
        0.031,
        11,
    );
    for j in 0..5 {
        m.block(
            WOOD,
            v(0., 0.426, 0.237 - 0.119 * j as f32),
            v(w, 0.043, 0.107),
            0.013,
        );
    }
    for j in 0..4 {
        let c = v(0., 0.518 + j as f32 * 0.104, -0.224 - j as f32 * 0.023);
        m.apply(c, Quat::from_rotation_x(-0.227), |m| {
            m.block(WOOD, V::ZERO, v(w, 0.043, 0.077), 0.008);
        });
        if j < 3 {
            m.block(WOOD, c + v(0., 0.044, 0.001), v(w, 0.062, 0.046), 0.008);
        }
        for s in [-1., 1.] {
            m.oval(
                GOLD,
                c + v(s * (w * 0.5 - 0.146), 0., 0.038),
                V::splat(0.008),
                7,
            );
        }
    }
}
