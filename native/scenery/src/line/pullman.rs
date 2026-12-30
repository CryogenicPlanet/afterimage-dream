//! Station saloons. Local +Z faces the platform, with the sill at y = -0.60.
//! Keep the furnishings shallow enough to leave an aisle between the two rows.
use super::*;

const JADE: Finish = surface("brocade", 0x245c56, 62, 3);
const WINE: Finish = surface("brocade", 0x862938, 57, 3);
const DAMASK: Finish = surface("brocade", 0x9c492e, 59, 3);
const NUT: Finish = surface("walnut", 0x773725, 39, 5).lit(2);
const HONEY: Finish = surface("oak", 0xbb6339, 41, 7).lit(3);
const TRIM: Finish = surface("coach metal", 0xf6c780, 19, 78).lit(1);
const SMOKE: Finish = surface("coach glass", 0x42617c, 16, 39).alpha(24);
const OPAL: Finish = surface("opal", 0xffbc70, 31, 4).lit(16);
const AMBER: Finish = surface("opal", 0xff9a48, 35, 8).lit(16);
const HIDE: Finish = surface("leather", 0xc26937, 42, 9).lit(3);
const PRINT: Finish = surface("silverprint", 0xf1cf99, 53, 3).lit(9);
const CHINA: Finish = surface("ivory", 0xffebbe, 29, 9).lit(4);

// A bronze casting with a narrow polished crown, a dark rubber reveal and
// a second rolled edge protecting the bowed glass inside the aperture.
fn frame(m: &mut Model, w: f32, h: f32, r: f32, glass: Finish) {
    surround(
        m,
        COPPER,
        w,
        h,
        &[
            (0., r, 0.),
            (0.009, r - 0.009, 0.018),
            (0.039, r - 0.039, 0.019),
        ],
    );
    surround(
        m,
        TRIM,
        w,
        h,
        &[
            (0.009, r - 0.009, 0.018),
            (0.019, r - 0.019, 0.031),
            (0.028, r - 0.028, 0.03),
            (0.032, r - 0.032, 0.019),
        ],
    );
    surround(
        m,
        GASKET,
        w,
        h,
        &[
            (0.039, r - 0.039, 0.019),
            (0.059, r - 0.059, -0.027),
            (0.078, r - 0.078, -0.056),
        ],
    );
    surround(
        m,
        BRASS,
        w,
        h,
        &[
            (0.054, r - 0.054, -0.016),
            (0.063, r - 0.063, -0.016),
            (0.067, r - 0.067, -0.041),
        ],
    );
    m.grid(glass, 8, 4, false, |u, t| {
        let x = 2. * u - 1.;
        let y = 2. * t - 1.;
        v(
            (w - 0.055) * x,
            (h - 0.055) * y,
            -0.029 - 0.014 * x * x - 0.008 * y * y,
        )
    });
}

// Curved flutes spring from the join between a pair of polished rails.
fn fan(m: &mut Model, span: f32, height: f32) {
    for s in [-1., 1.] {
        for j in 0..3 {
            let k = j as f32 / 3.;
            let toe = V::X * s * (0.049 - 0.049 * k);
            let head = v(s * span * (1. - k), height, 0.);
            m.grid(TRIM, 6, 2, false, |u, t| {
                let c = bezier(
                    [
                        toe,
                        toe + V::Y * height * 0.51,
                        head * 0.46 + V::Y * height * 0.48,
                        head,
                    ],
                    u,
                );
                c + v(
                    s * (t - 0.5) * mix(0.018, 0.009, u),
                    0.,
                    0.003 * (PI * t).sin(),
                )
            });
        }
    }
    m.block(BRASS, v(0., height * 0.5, 0.), v(0.013, height, 0.013), 0.);
}

pub(super) fn door(m: &mut Model, paint: Finish, front: bool) {
    // Cut the opening all the way through the body. Keep the grab rails,
    // latch and steps in the same place as the other service.
    for s in [-1., 1.] {
        m.block(paint, v(0.664 * s, 0.427, -0.087), v(0.19, 1.24, 0.114), 0.);
        m.block(GASKET, v(0.58 * s, 0., -0.056), v(0.069, 2.31, 0.111), 0.01);
    }
    m.block(GASKET, v(0., -0.65, -0.061), v(1.144, 1.015, 0.112), 0.);
    m.block(paint, v(0., -0.663, 0.014), v(1.113, 0.876, 0.075), 0.01);
    m.apply(v(0., 0.441, 0.053), Quat::IDENTITY, |m| {
        let (w, h, r) = if front {
            (0.399, 0.496, 0.23)
        } else {
            (0.366, 0.47, 0.16)
        };
        m.grid(paint, 32, 1, true, |u, t| {
            if t == 0. {
                outline(1. - u, 0.557, 0.668, 0.017)
            } else {
                outline(1. - u, w, h, r)
            }
        });
        frame(m, w, h, r, CAB);
        m.block(BLACK, v(0., 0., -0.744), v(1.14, 1.24, 0.054), 0.);
        for s in [-1., 1.] {
            m.block(NUT, v(0.488 * s, 0., -0.407), v(0.074, 1.14, 0.773), 0.);
            m.block(COPPER, v(0.409 * s, 0., -0.566), v(0.056, 1.115, 0.125), 0.);
            let bulb = v(0.377 * s, 0.018, -0.35);
            m.turn(
                if front { AMBER } else { HONEY },
                bulb,
                12,
                &[
                    (0.024, -0.126),
                    (0.051, -0.073),
                    (0.051, 0.073),
                    (0.024, 0.126),
                ],
            );
            for side in [-1., 1.] {
                let end = bulb + V::Y * (side * 0.114);
                m.rod(TRIM, end, end + V::Y * (side * 0.022), 0.039, 0.023, 10);
                m.rod(BRASS, end, end + V::X * (s * 0.084), 0.012, 0.017, 6);
            }
            for i in [-1., 0., 1.] {
                let strip = bulb + V::Z * 0.034 * i - V::X * (s * (0.05 - 0.012 * i * i));
                m.rod(
                    COPPER,
                    strip - V::Y * 0.077,
                    strip + V::Y * 0.077,
                    0.004,
                    0.004,
                    4,
                );
            }
            m.block(GASKET, v(0., 0.512 * s, -0.459), v(0.98, 0.113, 0.788), 0.);
        }
        let bar = 0.196;
        m.block(BRASS, v(0., bar, 0.), v(2. * w - 0.1, 0.021, 0.03), 0.);
        m.apply(V::Y * bar, Quat::IDENTITY, |m| {
            fan(m, 0.227, h - bar - 0.061)
        });
        m.block(NUT, v(0., 0., -0.699), v(0.621, 1.09, 0.035), 0.);
        for s in [-1., 1.] {
            m.block(COPPER, v(0.274 * s, 0., -0.67), v(0.014, 0.947, 0.035), 0.);
        }
        m.block(GASKET, v(0., 0.073, -0.674), v(0.419, 0.545, 0.025), 0.);
        m.grid(PANE, 1, 1, false, |u, t| {
            v(0.39 * (u - 0.5), 0.073 + 0.503 * (t - 0.5), -0.651)
        });
        for i in -2..=2 {
            m.block(
                COPPER,
                v(i as f32 * 0.071, -0.339, -0.667),
                v(0.031, 0.206, 0.036),
                0.,
            );
        }
    });
    m.block(COPPER, v(0., -0.221, 0.053), v(0.94, 0.022, 0.009), 0.);
    m.block(BRASS, v(0., -0.206, 0.056), v(0.936, 0.009, 0.013), 0.);
    door_fittings(m);
}

// Intersecting diagonal seams pull the upholstered face towards the timber
// shell at the button positions. The roll at the crest carries a sewn welt.
fn seat(m: &mut Model, fabric: Finish) {
    m.block(NUT, v(0., -0.376, -0.064), v(0.602, 0.79, 0.079), 0.);
    m.block(LEATHER, v(0., -0.567, 0.206), v(0.612, 0.161, 0.512), 0.);
    let front = |u: f32, t: f32| {
        let x = 2. * u - 1.;
        let a = PI * 3. * u;
        let b = PI * 2. * t;
        let fold = ((a + b).sin() * (a - b).sin()).abs();
        let tuck = 0.046 * (fold + 0.015).sqrt();
        let roll = 0.041 * (x.powi(8) + (2. * t - 1.).powi(10));
        v(
            x * (0.312 - 0.021 * t.powi(6)),
            mix(-0.524, 0.141 - 0.085 * x.powi(4), t),
            0.085 - 0.038 * t + tuck - roll,
        )
    };
    let rows = if m.distant { 8 } else { 16 };
    m.grid(fabric, 24, rows, false, front);
    let outside = |p: V, t: f32| p.lerp(p.with_z(-0.093), t);
    m.grid(LEATHER, 24, 1, false, |u, t| outside(front(u, 1.), t));
    // Model reduces grid columns at distance. Keep the vertical seams on
    // the row axis so both sides still meet every sample of the seat back.
    for edge in [0., 1.] {
        m.grid(LEATHER, 1, rows, false, |t, u| {
            outside(front(edge, u), if edge == 0. { 1. - t } else { t })
        });
    }
    if !m.distant {
        for j in 1..4 {
            for i in 1..6 {
                if (i + j) % 2 == 0 {
                    let p = front(i as f32 / 6., j as f32 / 4.);
                    m.grid(LEATHER, 6, 1, true, |u, t| {
                        let (s, c) = (TAU * u).sin_cos();
                        p + v(s, c, 0.) * (0.017 * (1. - t)) + V::Z * (0.012 + 0.008 * t)
                    });
                }
            }
        }
        m.tube(LINING, 4, 24, |t| (front(t, 1.) + V::Z * 0.002, 0.006));
    }
}

fn books(m: &mut Model, at: V) {
    for (i, cover) in [JADE, LEATHER, DAMASK].into_iter().enumerate() {
        let y = i as f32 * 0.047;
        m.apply(
            at + V::Y * y,
            Quat::from_rotation_y([0.086, -0.19, -0.041][i]),
            |m| {
                m.block(SILK, v(0., 0.023, 0.), v(0.21, 0.036, 0.138), 0.);
                for y in [0.003, 0.044] {
                    m.block(cover, v(0., y, 0.), v(0.222, 0.006, 0.151), 0.);
                }
                if i != 1 {
                    m.block(cover, v(0., 0.023, 0.069), v(0.222, 0.047, 0.021), 0.);
                    m.block(TRIM, v(0., 0.028, 0.081), v(0.079, 0.005, 0.003), 0.);
                    m.block(BRASS, v(0., 0.019, 0.081), v(0.042, 0.003, 0.003), 0.);
                    for x in [-0.081, 0.081] {
                        m.block(BRASS, v(x, 0.023, 0.08), v(0.006, 0.043, 0.005), 0.);
                    }
                }
            },
        )
    }
}

fn cup(m: &mut Model) {
    m.turn(
        CHINA,
        V::ZERO,
        14,
        &[
            (0., 0.),
            (0.068, 0.),
            (0.092, 0.014),
            (0.093, 0.02),
            (0.066, 0.012),
            (0.039, 0.013),
            (0.034, 0.026),
            (0.054, 0.061),
            (0.057, 0.098),
        ],
    );
    m.rod(BRASS, V::Y * 0.094, V::Y * 0.1, 0.058, 0.058, 14);
    m.grid(NUT, 12, 1, true, |u, t| {
        V::Y * 0.094 + radial(u * TAU) * t * 0.056
    });
    m.arc(
        CHINA,
        [
            v(0.049, 0.086, 0.),
            v(0.119, 0.099, 0.),
            v(0.086, 0.041, 0.),
            v(0.046, 0.041, 0.),
        ],
        0.008,
        0.008,
        7,
    );
}

fn carafe(m: &mut Model) {
    m.turn(
        BRASS,
        V::ZERO,
        16,
        &[
            (0.067, 0.),
            (0.084, 0.014),
            (0.061, 0.039),
            (0.103, 0.087),
            (0.094, 0.129),
            (0.062, 0.182),
            (0.042, 0.237),
            (0.05, 0.253),
            (0.038, 0.272),
            (0., 0.282),
        ],
    );
    m.oval(NUT, V::Y * 0.283, V::splat(0.022), 7);
    m.arc(
        NUT,
        [
            v(-0.048, 0.227, 0.),
            v(-0.172, 0.262, 0.),
            v(-0.185, 0.084, 0.),
            v(-0.072, 0.07, 0.),
        ],
        0.013,
        0.016,
        10,
    );
    m.arc(
        BRASS,
        [
            v(0.06, 0.094, 0.),
            v(0.119, 0.091, 0.),
            v(0.151, 0.224, 0.),
            v(0.192, 0.221, 0.),
        ],
        0.043,
        0.012,
        10,
    );
}

fn valise(m: &mut Model, leather: Finish) {
    m.block(leather, v(0., 0.137, 0.), v(0.456, 0.274, 0.204), 0.039);
    m.block(LEATHER, v(0., 0.137, 0.), v(0.458, 0.276, 0.016), 0.);
    m.block(COPPER, v(0., 0.137, 0.), v(0.461, 0.278, 0.005), 0.);
    for s in [-1., 1.] {
        m.block(NUT, v(s * 0.143, 0.137, 0.), v(0.041, 0.279, 0.211), 0.);
        for side in [-1., 1.] {
            let a = v(s * 0.199, 0.137 + side * 0.108, 0.099);
            m.block(COPPER, a, v(0.052, 0.052, 0.015), 0.);
            m.oval(BRASS, a + V::Z * 0.008, V::splat(0.006), 5);
        }
        m.block(TRIM, v(s * 0.143, 0.177, 0.107), v(0.051, 0.057, 0.012), 0.);
        m.block(
            LEATHER,
            v(s * 0.143, 0.179, 0.114),
            v(0.03, 0.033, 0.008),
            0.,
        );
        m.block(TRIM, v(s * 0.143, 0.168, 0.12), v(0.007, 0.027, 0.005), 0.);
        m.block(BRASS, v(s * 0.079, 0.276, 0.), v(0.043, 0.027, 0.047), 0.);
    }
    m.arc(
        LEATHER,
        [
            v(-0.076, 0.277, 0.),
            v(-0.079, 0.344, 0.),
            v(0.079, 0.344, 0.),
            v(0.076, 0.277, 0.),
        ],
        0.015,
        0.015,
        9,
    );
    m.apply(v(0.049, 0.258, 0.12), Quat::from_rotation_z(-0.282), |m| {
        m.block(SILK, -V::Y * 0.046, v(0.068, 0.107, 0.006), 0.);
        m.oval(BRASS, v(0., -0.011, 0.005), V::splat(0.008), 5);
        m.grid(DAMASK, 8, 1, true, |u, t| {
            let (s, c) = (TAU * u).sin_cos();
            v(0.018 * s * t, -0.047 + 0.018 * c * t, 0.004)
        });
        m.block(LEATHER, v(0., -0.079, 0.004), v(0.037, 0.004, 0.002), 0.);
    });
    m.arc(
        BRASS,
        [
            v(0.048, 0.251, 0.126),
            v(0.05, 0.285, 0.106),
            v(0.08, 0.296, 0.083),
            v(0.079, 0.29, 0.),
        ],
        0.003,
        0.003,
        5,
    );
}

// A fluted milk glass dome on a turned stem. Only the diffuser and the
// inner shade emit, so the ribs and the foot pick up the moving reflections.
fn reading_lamp(m: &mut Model) {
    m.turn(
        BRASS,
        V::ZERO,
        14,
        &[
            (0.104, 0.),
            (0.109, 0.013),
            (0.089, 0.027),
            (0.055, 0.03),
            (0.038, 0.051),
            (0.017, 0.097),
            (0.012, 0.236),
            (0.041, 0.262),
        ],
    );
    m.turn(
        HONEY,
        V::ZERO,
        10,
        &[
            (0.019, 0.063),
            (0.038, 0.098),
            (0.024, 0.139),
            (0.016, 0.163),
        ],
    );
    m.rod(TRIM, V::Y * 0.14, V::Y * 0.157, 0.028, 0.025, 12);
    m.turn(
        OPAL,
        V::ZERO,
        18,
        &[
            (0., 0.224),
            (0.071, 0.237),
            (0.128, 0.251),
            (0.102, 0.302),
            (0., 0.351),
        ],
    );
    m.grid(AMBER, 36, 6, true, |u, t| {
        let a = TAU * u;
        let y = 0.259 + 0.132 * t;
        let r = 0.159 * (1. - t * t * 0.963).sqrt() * (0.974 + 0.026 * (9. * a).cos());
        radial(a) * r + V::Y * y
    });
    m.turn(
        TRIM,
        V::ZERO,
        24,
        &[(0.126, 0.248), (0.16, 0.254), (0.16, 0.263), (0.151, 0.266)],
    );
    m.turn(
        BRASS,
        V::ZERO,
        12,
        &[
            (0.046, 0.385),
            (0.051, 0.394),
            (0.019, 0.402),
            (0.009, 0.427),
            (0., 0.432),
        ],
    );
    if !m.distant {
        for i in 0..9 {
            let axis = radial(TAU * i as f32 / 9.);
            m.tube(COPPER, 4, 5, |t| {
                let (s, c) = (t * 1.341).sin_cos();
                (axis * (0.159 * c) + V::Y * (0.259 + 0.132 * s), 0.004)
            });
        }
    }
}

fn drape(m: &mut Model, cloth: Finish, side: f32, width: f32, tied: bool) {
    let point = |u: f32, t: f32| {
        let pull = if tied { (t - 0.39).abs() } else { 0. };
        let spread = width * (1. + 1.12 * pull) + 0.32 * pull * pull;
        let pleats = if tied { 3. } else { 4. };
        let wave = (u * TAU * pleats + side * t * 0.75 + pull).cos();
        let depth = if tied { 0.016 + 0.022 * pull } else { 0.037 };
        v(
            (0.673 - u * spread) * side,
            t * 1.19 - 0.602,
            -0.115 - 0.037 * pull + wave * depth,
        )
    };
    m.grid(
        cloth,
        if tied { 15 } else { 20 },
        if tied { 8 } else { 4 },
        false,
        point,
    );
    if !m.distant {
        m.tube(if tied { LINING } else { COPPER }, 4, 9, |t| {
            (point(1., t) + V::Z * 0.004, 0.006)
        });
    }
    if tied && !m.distant {
        let cord = |t: f32| point(t, 0.39) + v(0., -0.028 * (t * PI).sin(), 0.037);
        m.tube(TRIM, 5, 6, |t| (cord(t), 0.008));
        let tie = cord(0.91);
        m.turn(
            LINING,
            tie,
            7,
            &[
                (0.018, -0.096),
                (0.011, -0.06),
                (0.003, -0.047),
                (0.006, 0.),
            ],
        );
        m.oval(BRASS, tie - V::Y * 0.041, V::splat(0.014), 6);
    }
}

fn pendant(m: &mut Model, drop: f32) {
    m.rod(BRASS, V::Y * drop, V::ZERO, 0.009, 0.014, 7);
    m.turn(
        BRASS,
        V::ZERO,
        14,
        &[
            (0.075, -0.037),
            (0.079, -0.009),
            (0.024, 0.016),
            (0.018, 0.037),
        ],
    );
    m.turn(
        OPAL,
        V::ZERO,
        16,
        &[
            (0., -0.179),
            (0.072, -0.152),
            (0.092, -0.086),
            (0.072, -0.032),
        ],
    );
    m.turn(
        COPPER,
        V::ZERO,
        14,
        &[
            (0., -0.213),
            (0.016, -0.204),
            (0.045, -0.179),
            (0.052, -0.16),
        ],
    );
    for i in 0..6 {
        let dir = radial(TAU * i as f32 / 6.);
        let p = V::Y * -0.085 + dir * 0.095;
        m.rod(BRASS, V::Y * -0.031 + dir * 0.076, p, 0.004, 0.004, 5);
        m.rod(BRASS, p, V::Y * -0.158 + dir * 0.073, 0.004, 0.004, 5);
    }
    m.rod(TRIM, -V::Y * 0.085, -V::Y * 0.074, 0.094, 0.093, 16);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bay {
    Luggage,
    Study,
    Coffee,
    Closed,
    Tea,
    Porter,
    Berth,
    Library,
}

use Bay::*;

fn window_bay(m: &mut Model, paint: Finish, pitch: f32, bay: Bay, night: bool) {
    let w = 0.656;
    let h = 0.536;
    let radius = if matches!(bay, Coffee | Porter) {
        0.238
    } else {
        0.152
    };
    surround(
        m,
        paint,
        w,
        h,
        &[(w - pitch * 0.5, 0., 0.), (0., radius, 0.)],
    );
    frame(m, w, h, radius, if night { PANE } else { SMOKE });
    if matches!(bay, Study | Coffee | Porter | Berth) {
        m.block(BRASS, v(0., 0.293, -0.012), v(1.208, 0.017, 0.022), 0.);
        if matches!(bay, Coffee | Porter) {
            m.apply(v(0., 0.293, -0.013), Quat::IDENTITY, |m| {
                fan(m, 0.286, 0.178)
            });
        }
    }
    let half = pitch * 0.5;
    let wall = if night { INK } else { NUT };
    m.block(wall, v(0., 0., -1.17), v(pitch, 1.975, 0.062), 0.);
    m.block(GASKET, v(0., -0.813, -0.59), v(pitch, 0.114, 1.164), 0.);
    m.block(wall, v(0., 0.55, -0.608), v(pitch, 0.064, 1.156), 0.);
    m.block(NUT, v(0., -0.479, -0.108), v(1.33, 0.058, 0.173), 0.);
    for s in [-1., 1.] {
        let x = s * (half - 0.021);
        m.block(wall, v(x, -0.078, -0.595), v(0.042, 1.45, 1.151), 0.);
        m.block(
            COPPER,
            v(x - s * 0.026, 0.274, -0.649),
            v(0.021, 0.034, 0.999),
            0.,
        );
        if !night {
            m.block(
                HONEY,
                v(x - s * 0.025, 0.039, -0.54),
                v(0.012, 0.416, 0.697),
                0.,
            );
            for z in [-0.891, -0.201] {
                m.block(
                    COPPER,
                    v(x - s * 0.035, 0.055, z),
                    v(0.014, 0.421, 0.014),
                    0.,
                );
            }
        }
    }
    let (cloth, left, right) = match bay {
        Library => (DAMASK, 0.137, 0.174),
        Berth => (JADE, 0.348, 0.512),
        Porter => (WINE, 0.222, 0.09),
        Tea => (JADE, 0.104, 0.248),
        Closed => (LEATHER, 0.648, 0.686),
        Coffee => (DAMASK, 0.161, 0.189),
        Study => (WINE, 0.239, 0.119),
        Luggage => (JADE, 0.481, 0.393),
    };
    drape(m, cloth, -1., left, !night);
    drape(m, cloth, 1., right, !night);
}

fn luggage_rack(m: &mut Model, loaded: bool) {
    let bench_y = if loaded { 0.148 } else { 0.354 };
    m.block(WOOD, v(0., bench_y, -0.961), v(1.36, 0.033, 0.373), 0.);
    m.block(BRASS, v(0., bench_y, -0.77), v(1.357, 0.023, 0.023), 0.);
    for s in [-1., 1.] {
        m.rod(
            COPPER,
            v(s * 0.547, bench_y, -0.771),
            v(s * 0.547, 0.531, -0.771),
            0.01,
            0.01,
            6,
        );
    }
    if loaded && !m.distant {
        m.apply(
            v(0.146, bench_y + 0.017, -0.908),
            Quat::from_rotation_y(-0.108),
            |m| valise(m, DAMASK),
        );
    }
}

// The seed rotates the same eight furnished bays along the coach. Position
// lights near the window on the approach side so the platform sees both
// their source and the furniture behind them at a grazing angle.
pub(super) fn saloon(m: &mut Model, paint: Finish, pitch: f32, suite: i32) {
    let bay = [Luggage, Study, Coffee, Closed, Tea, Porter, Berth, Library][suite as usize];
    let night = matches!(bay, Luggage | Closed | Berth);
    window_bay(m, paint, pitch, bay, night);
    if bay == Closed {
        return;
    }
    let loaded = matches!(bay, Luggage | Tea | Berth);
    luggage_rack(m, loaded);
    if night {
        m.block(
            if bay == Berth { HONEY } else { AMBER },
            v(0., 0.122, -0.929),
            v(0.958, 0.025, 0.047),
            0.,
        );
        m.block(INK, v(0., -0.277, -0.762), v(1.12, 0.601, 0.268), 0.091);
        m.block(NUT, v(0., 0.038, -0.749), v(1.18, 0.034, 0.283), 0.);
        return;
    }
    if bay == Library && !m.distant {
        // Same contact sheet as the hotel's darkroom. This print is fixed
        // to the rear partition, independent of the player's exposures.
        m.block(BRASS, v(-0.052, 0.184, -1.118), v(0.472, 0.235, 0.039), 0.);
        m.block(NUT, v(-0.052, 0.184, -1.096), v(0.452, 0.216, 0.012), 0.);
        m.grid(PRINT, 1, 1, false, |u, t| {
            v((u - 0.5) * 0.431 - 0.052, 0.088 + t * 0.192, -1.086)
        });
    }
    let fabric = if matches!(bay, Coffee | Tea) {
        JADE
    } else {
        WINE
    };
    m.apply(
        v(0.183, if loaded { -0.028 } else { 0. }, -0.96),
        Quat::from_rotation_y(-0.194),
        |m| seat(m, fabric),
    );
    m.apply(v(-0.526, 0., -0.514), Quat::from_rotation_y(1.414), |m| {
        seat(m, fabric)
    });
    let desk = -0.306;
    m.block(
        NUT,
        v(0.01, desk - 0.025, -0.362),
        v(0.759, 0.05, 0.396),
        0.017,
    );
    m.block(
        BRASS,
        v(0.01, desk - 0.021, -0.162),
        v(0.749, 0.012, 0.01),
        0.,
    );
    m.rod(
        WOOD,
        v(0., -0.762, -0.36),
        v(0., desk - 0.038, -0.36),
        0.062,
        0.053,
        8,
    );
    match bay {
        Library | Coffee => {
            let sign = if bay == Library { 1. } else { -1. };
            m.apply(v(-0.208 * sign, desk, -0.28), Quat::IDENTITY, reading_lamp);
            if !m.distant {
                if bay == Library {
                    books(m, v(0.158, desk, -0.294));
                } else {
                    m.apply(v(-0.145, desk, -0.326), Quat::IDENTITY, cup);
                }
            }
        }
        Porter | Study => {
            let p = if bay == Study {
                v(0.197, 0.244, -0.49)
            } else {
                v(-0.317, 0.285, -0.264)
            };
            m.apply(p, Quat::IDENTITY, |m| pendant(m, 0.533 - p.y));
            if bay == Porter {
                m.apply(v(0.076, desk, -0.333), Quat::from_rotation_y(-0.119), |m| {
                    valise(m, HIDE)
                });
            } else if !m.distant {
                books(m, v(-0.129, desk, -0.351));
                m.apply(v(0.17, desk, -0.299), Quat::IDENTITY, cup);
            }
        }
        Tea => {
            m.apply(v(-0.303, 0.353, -0.419), Quat::IDENTITY, |m| {
                pendant(m, 0.178)
            });
            m.apply(v(-0.124, desk, -0.347), Quat::IDENTITY, carafe);
            if !m.distant {
                m.apply(v(0.136, desk, -0.297), Quat::IDENTITY, cup);
            }
            let blind = |u: f32, t: f32| {
                v(
                    1.215 * (u - 0.5),
                    0.145 + 0.394 * t + 0.02 * (TAU * 4. * u).cos() * (1. - t),
                    -0.193 - 0.019 * (TAU * 2.15 * t).cos(),
                )
            };
            m.grid(LINING, 24, 12, false, blind);
            m.tube(BRASS, 5, 24, |u| (blind(u, 0.), 0.008));
            m.tube(NUT, 4, 24, |u| (blind(u, 0.06) + V::Z * 0.003, 0.004));
        }
        Luggage | Berth | Closed => unreachable!("unlit bays have no writing table"),
    }
}
