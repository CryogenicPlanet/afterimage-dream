//! Streamlined night train and platform furniture. +Z points along the line.
//! The flange extends below the running surface and faces the track centre.
use crate::model::*;
mod pullman;
mod sleeper;
pub const HALF_GAUGE: f32 = 0.753;
pub const AXLE: f32 = 0.436;
pub const WHEEL: f32 = 0.411;
pub const TREAD: f32 = AXLE - WHEEL;
pub const TRUCKS: [f32; 2] = [-5.75, 5.63];
pub const JOURNAL: f32 = 0.97;
const STEEL_DARK: Finish = surface("steel", 0x45444c, 43, 67);
const WOOD: Finish = surface("oak", 0x875236, 43, 6);
const SEA: Finish = surface("enamel", 0x274d4a, 32, 49);
const GASKET: Finish = surface("tyre", 0x211b23, 72, 4);
const IRON: Finish = surface("coach metal", 0x5f565c, 42, 69);
const NICKEL: Finish = surface("coach metal", 0xcad4d8, 22, 83);
const BRASS: Finish = surface("coach metal", 0xeab46c, 21, 82);
const COPPER: Finish = surface("coach metal", 0x96532b, 31, 75);
const BLACK: Finish = surface("coach lacquer", 0x241e28, 27, 44);
const CREAM: Finish = surface("coach lacquer", 0xe6b77b, 25, 24);
const ROOF: Finish = surface("coach lacquer", 0x3d3844, 36, 49);
const CAB: Finish = surface("coach glass", 0x325b76, 14, 42).alpha(55);
const PANE: Finish = surface("coach glass", 0x467187, 14, 42).alpha(29);
const BEAM: Finish = surface("headlamp", 0xfff3db, 24, 3).lit(78);
const LENS: Finish = surface("fresnel lens", 0xffd899, 16, 46);
const LAMP: Finish = surface("opal", 0xffc185, 27, 0).lit(25);
const VELVET: Finish = surface("brocade", 0x932429, 61, 2);
const LINING: Finish = surface("brocade", 0xd18a52, 63, 3);
const SILK: Finish = surface("brocade", 0xd8a476, 55, 1);
const LEATHER: Finish = surface("brocade", 0x54222b, 44, 4);

// These two meshes are also instanced independently by a moving consist.
fn wheelset(m: &mut Model) {
    m.rod(IRON, -V::X, V::X, 0.083, 0.083, 12);
    for s in [-1., 1.] {
        m.apply(
            V::X * (HALF_GAUGE * s),
            Quat::from_rotation_z(-s * HALF_PI),
            |m| {
                m.turn(
                    IRON,
                    V::ZERO,
                    32,
                    &[
                        (0., -0.104),
                        (WHEEL, -0.104),
                        (AXLE, -0.086),
                        (AXLE, -0.070),
                        (WHEEL, -0.056),
                        (WHEEL, 0.08),
                        (0.39, 0.086),
                        (0.329, 0.086),
                        (0.301, 0.041),
                        (0.14, 0.041),
                        (0.111, 0.097),
                        (0., 0.097),
                    ],
                );
                m.turn(
                    NICKEL,
                    V::ZERO,
                    32,
                    &[
                        (0.410, -0.051),
                        (WHEEL, 0.064),
                        (0.406, 0.083),
                        (0.38, 0.092),
                        (0.354, 0.089),
                    ],
                );
                m.turn(
                    COPPER,
                    V::ZERO,
                    32,
                    &[(0.354, 0.088), (0.334, 0.091), (0.317, 0.075)],
                );
                for i in 0..8 {
                    let offset = radial(TAU * i as f32 / 8.);
                    m.rod(
                        IRON,
                        offset * 0.117 + V::Y * 0.059,
                        offset * 0.313 + V::Y * 0.053,
                        0.029,
                        0.019,
                        6,
                    );
                    let p = radial(TAU * (i as f32 + 0.5) / 8.) * 0.226 + V::Y * 0.046;
                    m.grid(GASKET, 8, 1, true, |u, t| {
                        p + radial(TAU * u) * 0.053 * (1. - t)
                    });
                }
            },
        );
    }
}
fn truck(m: &mut Model) {
    m.block(IRON, v(0., 0.386, 0.), v(1.44, 0.17, 2.62), 0.027);
    for s in [-1., 1.] {
        let x = s * 1.012;
        for d in [-1., 1.] {
            let z = d * JOURNAL;
            m.block(IRON, v(x, 0.03, z), v(0.208, 0.33, 0.307), 0.048);
            m.apply(
                v(1.132 * s, 0., z),
                Quat::from_rotation_z(-s * HALF_PI),
                |m| {
                    m.turn(
                        IRON,
                        V::ZERO,
                        16,
                        &[
                            (0.143, -0.04),
                            (0.149, 0.),
                            (0.124, 0.022),
                            (0.099, 0.026),
                            (0.091, 0.06),
                            (0., 0.064),
                        ],
                    );
                    m.ring(BRASS, V::Y * 0.025, 0.101, 0.011, 14);
                    m.disc(COPPER, V::Y * 0.065, 0.067, 0.019, 8);
                },
            );
            let outer = v(x, 0.09, z);
            let waist = v(x, -0.097, 0.422 * d);
            m.rod(IRON, waist, outer, 0.074, 0.082, 7);
            m.rod(
                NICKEL,
                waist + V::X * s * 0.067,
                outer + V::X * s * 0.064,
                0.012,
                0.012,
                6,
            );
            m.rod(IRON, v(x, 0.239, d * 0.3), outer, 0.07, 0.084, 7);
            m.rod(IRON, outer, v(x, 0.313, d * 1.247), 0.056, 0.073, 7);
            m.block(IRON, v(x, 0.31, d * 0.857), v(0.14, 0.11, 0.95), 0.018);
            let spring = v(x, 0., d * 0.283);
            m.rod(
                GASKET,
                spring - V::Y * 0.10,
                spring + V::Y * 0.322,
                0.088,
                0.089,
                9,
            );
            m.tube(IRON, 6, if m.distant { 16 } else { 37 }, |u| {
                (
                    spring + radial(TAU * 4.25 * u) * 0.103 + V::Y * (u * 0.339 - 0.083),
                    0.022,
                )
            });
            m.rod(
                IRON,
                v(s * 0.932, 0.192, z),
                v(s * 0.932, 0.46, z),
                0.069,
                0.078,
                8,
            );
        }
        m.block(IRON, v(x, -0.10, 0.), v(0.223, 0.123, 0.96), 0.023);
        m.block(IRON, v(x, 0.26, 0.), v(0.235, 0.107, 1.06), 0.023);
        m.disc(IRON, v(x, 0.401, 0.), 0.198, 0.261, 12);
        m.rod(
            COPPER,
            v(1.154 * s, -0.083, -0.42),
            v(1.154 * s, -0.083, 0.42),
            0.021,
            0.021,
            6,
        );
    }
}

// Horizontal stations of one continuous body. The windscreen, lower fairing,
// roof and coach lines share this section from the straight flank to the nose.
const SHOULDER: f32 = 6.19;
const REAR: f32 = -8.012;
const SIDE: f32 = 1.463;
// Profile indices where the side walls give way to separate glazing.
const SILL: usize = 8;
const WINDSCREEN: usize = 11;
const BROW: usize = 13;
const EAVES: usize = 15;
const PROFILE: &[(f32, f32, f32)] = &[
    (0.37, 1.01, 8.43),
    (0.50, 1.20, 8.57),
    (0.77, 1.334, 8.691),
    (0.85, 1.391, 8.728),
    (0.949, 1.432, 8.759),
    (1.11, 1.453, 8.801),
    (1.63, 1.475, 8.854),
    (1.86, 1.477, 8.821),
    (1.948, SIDE, 8.762),
    (2.047, SIDE, 8.675),
    (2.176, SIDE, 8.515),
    (2.3, SIDE, 8.362),
    (3.09, SIDE, 7.897),
    (3.15, SIDE, 7.861),
    (3.275, 1.462, 7.803),
    (3.366, 1.45, 7.768),
    (3.475, 1.413, 7.70),
    (3.624, 1.345, 7.613),
    (3.75, 1.224, 7.49),
    (3.875, 1.04, 7.35),
    (3.97, 0.802, 7.163),
    (4.035, 0.512, 6.868),
    (4.068, 0.244, 6.51),
    (4.079, 0., SHOULDER),
];
fn section(y: f32) -> (f32, f32) {
    let i = PROFILE
        .partition_point(|k| k.0 < y)
        .clamp(1, PROFILE.len() - 1);
    let (a, b, c) = PROFILE[i - 1];
    let (d, e, f) = PROFILE[i];
    let t = ((y - a) / (d - a)).clamp(0., 1.);
    (mix(b, e, t), mix(c, f, t))
}
fn nose(y: f32, a: f32, offset: f32) -> V {
    let (w, end) = section(y);
    let (s, c) = a.sin_cos();
    v(
        s * (w + offset),
        y,
        SHOULDER + c * (end - SHOULDER + offset),
    )
}
fn shell(m: &mut Model, mat: Finish, lo: usize, hi: usize, flank: bool) {
    let y = |t: f32| PROFILE[lo + ((hi - lo) as f32 * t).round() as usize].0;
    m.grid(mat, 48, hi - lo, false, |u, t| {
        nose(y(t), PI * (u - 0.5), 0.)
    });
    if flank {
        for s in [-1., 1.] {
            m.grid(mat, 1, hi - lo, false, |u, t| {
                let y = y(t);
                v(
                    section(y).0 * s,
                    y,
                    mix(REAR, SHOULDER, if s > 0. { 1. - u } else { u }),
                )
            });
        }
        m.grid(mat, 1, hi - lo, false, |u, t| {
            let y = y(t);
            v(section(y).0 * (1. - 2. * u), y, REAR)
        });
    }
}
fn stripe(m: &mut Model, mat: Finish, h: f32, width: f32, fall: f32) {
    let offset = 0.012;
    let level = |t: f32| h + (t - 0.5) * width;
    for s in [-1., 1.] {
        m.grid(mat, 1, 2, false, |u, t| {
            let y = level(t);
            v(
                (section(y).0 + offset) * s,
                y,
                mix(REAR, SHOULDER, if s > 0. { 1. - u } else { u }),
            )
        });
    }
    m.grid(mat, 48, 2, false, |u, t| {
        let a = (u - 0.5) * PI;
        nose(level(t) - fall * (1. - a.abs().sin()).powi(2), a, offset)
    });
}
// A mitred reveal. Zero radius produces a square outer perimeter that tiles
// exactly against the next window even with half as many distant samples.
fn outline(u: f32, w: f32, h: f32, r: f32) -> V {
    let k = ((u * 4.).floor() as i32).min(3);
    let t = u * 4. - k as f32;
    let point = |i: i32, t: f32| {
        let x = if i < 2 { 1. } else { -1. };
        let y = if i == 0 || i == 3 { 1. } else { -1. };
        let (s, c) = (HALF_PI * (i as f32 + t)).sin_cos();
        v((w - r) * x + s * r, (h - r) * y + c * r, 0.)
    };
    if t < 0.75 {
        point(k, t / 0.75)
    } else {
        point(k, 1.).lerp(point((k + 1) % 4, 0.), (t - 0.75) * 4.)
    }
}
fn surround(m: &mut Model, mat: Finish, w: f32, h: f32, profile: &[(f32, f32, f32)]) {
    let n = profile.len() - 1;
    m.grid(mat, 32, n, true, |u, t| {
        let (inset, r, d) = profile[(t * n as f32).round() as usize];
        outline(1. - u, w - inset, h - inset, r) + V::Z * d
    });
}
fn window_frame(m: &mut Model, w: f32, h: f32) {
    surround(
        m,
        BRASS,
        w,
        h,
        &[
            (0., 0.161, 0.),
            (0.012, 0.149, 0.023),
            (0.046, 0.115, 0.024),
            (0.054, 0.107, 0.010),
        ],
    );
    surround(
        m,
        IRON,
        w,
        h,
        &[
            (0.054, 0.107, 0.01),
            (0.064, 0.097, -0.032),
            (0.073, 0.088, -0.04),
        ],
    );
}
fn door_fittings(m: &mut Model) {
    surround(
        m,
        COPPER,
        0.473,
        1.02,
        &[(0., 0.075, 0.054), (0.014, 0.061, 0.054)],
    );
    // Rubber door weather-seal strips along the vertical jambs and bottom sill.
    for s in [-1., 1.] {
        m.block(GASKET, v(s * 0.565, 0., 0.044), v(0.024, 2.08, 0.028), 0.006);
        // Heavy cast-bronze butt hinges along the hinged door edge.
        if s < 0. {
            for hy in [-0.74, 0.04, 0.72] {
                m.rod(
                    COPPER,
                    v(s * 0.558, hy - 0.055, 0.068),
                    v(s * 0.558, hy + 0.055, 0.068),
                    0.014,
                    0.014,
                    8,
                );
            }
        }
        let a = v(s * 0.54, -0.73, 0.115);
        m.rod(BRASS, a, a + V::Y * 0.93, 0.021, 0.021, 8);
        for h in [0., 0.93] {
            m.rod(
                BRASS,
                a + V::Y * h,
                a + V::Y * h - V::Z * 0.107,
                0.024,
                0.028,
                8,
            );
        }
    }
    // Scuffed brass kickplate along the lower door panel.
    m.block(COPPER, v(0., -0.97, 0.055), v(0.94, 0.11, 0.012), 0.003);
    for i in 0..4 {
        let y = -0.766 + i as f32 * 0.078;
        m.block(IRON, v(0., y, 0.056), v(0.636, 0.043, 0.027), 0.);
        m.block(COPPER, v(0., y + 0.018, 0.073), v(0.642, 0.016, 0.014), 0.);
    }
    m.block(
        BRASS,
        v(0.331, -0.192, 0.123),
        v(0.188, 0.033, 0.057),
        0.012,
    );
    m.block(
        COPPER,
        v(0.41, -0.205, 0.081),
        v(0.059, 0.169, 0.052),
        0.012,
    );
    for (y, d) in [(-1.13, 0.102), (-1.322, 0.159), (-1.514, 0.1885)] {
        m.block(
            IRON,
            v(0., y, d * 0.5 - 0.035),
            v(1.057, 0.069, d + 0.07),
            0.017,
        );
        m.block(BRASS, v(0., y, d), v(1.05, 0.041, 0.011), 0.);
        // Raised anti-slip wear treads worn bright along the middle of each step.
        if !m.distant {
            for k in -4..=4 {
                m.block(
                    NICKEL,
                    v(k as f32 * 0.095, y + 0.036, d - 0.045),
                    v(0.052, 0.006, 0.065),
                    0.002,
                );
            }
        }
    }
    for s in [-1., 1.] {
        m.block(
            IRON,
            v(0.456 * s, -1.332, 0.025),
            v(0.063, 0.419, 0.137),
            0.,
        );
    }
}
// A polished, deep reflector with a warm filament behind a ridged lens.
fn headlight(m: &mut Model, p: V, angle: f32, size: f32) {
    m.apply(
        p,
        Quat::from_rotation_y(angle) * Quat::from_rotation_x(HALF_PI),
        |m| {
            let rings = |m: &mut Model, mat: Finish, profile: &[(f32, f32)]| {
                let n = profile.len() - 1;
                m.grid(mat, if size < 0.13 { 14 } else { 24 }, n, true, |u, t| {
                    let (r, d) = profile[(n as f32 * t).round() as usize];
                    (radial(TAU * u) * r + V::Y * d) * size
                });
            };
            rings(
                m,
                BLACK,
                &[(1.28, -0.74), (1.25, -0.11), (1.21, 0.016), (1.15, 0.086)],
            );
            rings(
                m,
                BRASS,
                &[
                    (1.177, -0.004),
                    (1.195, 0.108),
                    (1.122, 0.228),
                    (1.021, 0.221),
                    (0.997, 0.161),
                ],
            );
            rings(
                m,
                NICKEL,
                &[(1.012, 0.17), (0.894, 0.21), (0.843, 0.138), (0.808, 0.012)],
            );
            rings(
                m,
                LENS,
                &[
                    (0.833, 0.112),
                    (0.776, 0.19),
                    (0.71, 0.227),
                    (0.685, 0.21),
                    (0.579, 0.244),
                    (0.537, 0.221),
                    (0.484, 0.252),
                    (0.39, 0.272),
                ],
            );
            rings(m, BEAM, &[(0.401, 0.264), (0.322, 0.285), (0., 0.289)]);
        },
    );
}

fn cab(m: &mut Model, paint: Finish, service: Service) {
    // A full wrap to the side windows, split by a central mullion, with
    // wiper arms resting on the same curved screen.
    let moving = matches!(service, Service::Sleeper);
    let glass = if moving { sleeper::SCREEN } else { CAB };
    shell(m, glass, WINDSCREEN, BROW, false);
    for (h, r) in [(2.287, 0.026), (3.155, 0.035)] {
        m.tube(BRASS, 6, 38, |t| (nose(h, (t - 0.5) * PI, 0.018), r));
    }
    for a in [-1.556, -0.904, 0., 0.904, 1.556] {
        m.tube(paint, 9, 4, |t| (nose(2.296 + 0.855 * t, a, 0.003), 0.039));
        m.tube(BRASS, 6, 4, |t| (nose(2.294 + 0.862 * t, a, 0.044), 0.013));
    }
    for s in [-1., 1.] {
        let pivot = nose(2.31, 0.731 * s, 0.043);
        m.oval(BRASS, pivot, V::splat(0.042), 8);
        m.tube(IRON, 6, 7, |t| {
            (
                nose(2.31 + t * 0.284, (0.731 - 0.413 * t) * s, 0.043),
                0.012,
            )
        });
        m.tube(GASKET, 5, 7, |t| {
            (
                nose(2.552 + t * 0.129, (0.107 + t * 0.572) * s, 0.045),
                0.021,
            )
        });
        if moving {
            continue;
        }
        m.block(
            LEATHER,
            v(s * 0.48, 2.401, 6.515),
            v(0.55, 0.693, 0.206),
            0.081,
        );
        m.block(
            GASKET,
            v(s * 0.48, 2.67, 6.487),
            v(0.329, 0.222, 0.151),
            0.056,
        );
        m.block(
            LAMP,
            v(s * 0.54, 3.24, 6.354),
            v(0.479, 0.048, 0.113),
            0.019,
        );
        m.block(IRON, v(s * 0.614, 2.279, 7.27), v(0.8, 0.18, 0.44), 0.036);
        for j in 0..3 {
            let p = v(s * (0.426 + j as f32 * 0.176), 2.376, 7.137);
            m.disc(if j == 0 { LAMP } else { COPPER }, p, 0.045, 0.017, 10);
        }
    }
    if moving {
        return sleeper::controls(m);
    }
    m.apply(v(0.614, 2.537, 6.987), Quat::from_rotation_x(-0.73), |m| {
        m.ring(GASKET, V::ZERO, 0.191, 0.019, 18);
        m.rod(IRON, -V::X * 0.19, V::X * 0.19, 0.014, 0.014, 6);
        m.rod(IRON, V::ZERO, -V::Y * 0.591, 0.028, 0.045, 8);
    });
    m.block(LEATHER, v(0., 2.698, 6.101), v(2.80, 1.38, 0.117), 0.016);
    m.block(WOOD, v(0., 2.134, 6.981), v(2.16, 0.19, 1.244), 0.042);
    m.block(GASKET, v(0., 3.314, 6.817), v(1.832, 0.132, 1.019), 0.036);
}
fn pilot(m: &mut Model) {
    // Shallow ribbed valance, buffers and the sprung coupling below the light.
    for s in [-1., 1.] {
        headlight(m, nose(1.692, 0.683 * s, 0.044), s * 0.927, 0.157);
        headlight(m, nose(1.692, 0.93 * s, 0.036), s * 1.05, 0.075);
        for j in 0..3 {
            let k = j as f32;
            m.tube(BRASS, 6, 13, |u| {
                (
                    nose(
                        1.49 - 0.074 * k + u * (0.032 + 0.032 * k),
                        s * (0.159 + u * (0.365 - 0.082 * k)),
                        0.016,
                    ),
                    0.023 - 0.012 * u,
                )
            });
        }
        let p = v(0.75 * s, 0.889, 8.596);
        m.apply(p, Quat::from_rotation_x(HALF_PI), |m| {
            m.turn(
                IRON,
                V::ZERO,
                14,
                &[
                    (0.13, -0.481),
                    (0.13, 0.032),
                    (0.109, 0.089),
                    (0.091, 0.13),
                    (0.091, 0.202),
                ],
            );
            m.disc(NICKEL, V::Y * 0.12, 0.105, 0.047, 14);
        });
        m.block(IRON, p + V::Z * 0.204, v(0.448, 0.282, 0.111), 0.051);
        m.block(GASKET, p + V::Z * 0.263, v(0.405, 0.237, 0.045), 0.022);
        let a = v(s * 0.345, 0.844, 8.721);
        m.arc(
            GASKET,
            [
                a,
                a + v(0., -0.47, 0.25),
                a + v(0.33 * s, -0.494, 0.11),
                a + v(0.29 * s, -0.284, -0.38),
            ],
            0.031,
            0.038,
            11,
        );
        m.rod(COPPER, a, a + v(0., -0.105, 0.041), 0.045, 0.045, 8);
    }
    for j in 0..4 {
        let y = 0.496 + j as f32 * 0.073;
        m.tube(IRON, 6, 34, |u| {
            (nose(y, (2. + 0.11 * j as f32) * (u - 0.5), 0.017), 0.021)
        });
    }
    m.block(IRON, v(0., 0.904, 8.761), v(0.376, 0.223, 0.337), 0.033);
    m.block(GASKET, v(0., 0.901, 8.924), v(0.282, 0.194, 0.247), 0.017);
    m.block(IRON, v(-0.097, 0.941, 8.983), v(0.194, 0.125, 0.123), 0.022);
    headlight(m, v(0., 1.621, 8.887), 0., 0.206);
    headlight(m, v(0., 3.435, 7.767), 0., 0.102);
}
fn crown(m: &mut Model) {
    // Flanged roof sheets, low radiator grilles and louvred intakes.
    for j in 0..10 {
        let z = -7.69 + j as f32 * 1.483;
        m.tube(IRON, 5, 20, |u| {
            let a = (u - 0.5) * 2.76;
            let y = 3.398 + 0.691 * a.cos();
            (v(1.441 * a.sin(), y, z), 0.015)
        });
    }
    for z in [-6.54, -2.04, 2.428, 5.114] {
        m.block(IRON, v(0., 4.054, z), v(0.819, 0.15, 1.25), 0.061);
        m.block(GASKET, v(0., 4.126, z), v(0.695, 0.025, 1.114), 0.);
        for j in 0..10 {
            m.block(
                IRON,
                v(0., 4.137, z - 0.49 + j as f32 * 0.108),
                v(0.665, 0.019, 0.051),
                0.,
            );
        }
    }
    for s in [-1., 1.] {
        let y = 3.79;
        m.rod(
            IRON,
            v(s * 1.173, y, -7.75),
            v(s * 1.173, y, 5.76),
            0.029,
            0.029,
            7,
        );
        for z in [-5.94, -2.104, 1.18, 4.31] {
            m.block(BLACK, v(1.368 * s, 3.536, z), v(0.133, 0.19, 1.47), 0.047);
            for k in 0..12 {
                m.block(
                    IRON,
                    v(1.433 * s, 3.54, z - 0.631 + k as f32 * 0.1145),
                    v(0.018, 0.15, 0.041),
                    0.,
                );
            }
        }
    }
}

// A winged crescent cast into each side. The wings and the gold lip follow
// the tumblehome instead of floating in front of the lower panels.
fn crest(m: &mut Model, s: f32) {
    let z = -0.83;
    let h = 1.418;
    m.apply(
        v(s * 1.476, h, z),
        Quat::from_rotation_z(-s * HALF_PI),
        |m| {
            m.turn(
                BRASS,
                V::ZERO,
                32,
                &[
                    (0.225, -0.021),
                    (0.234, 0.006),
                    (0.212, 0.034),
                    (0.19, 0.036),
                    (0.17, 0.019),
                ],
            );
            m.disc(BLACK, V::Y * 0.01, 0.188, 0.033, 30);
            m.grid(BRASS, 20, 3, false, |u, t| {
                let a = (u - 0.5) * PI * 1.34;
                let r = 0.151 - 0.081 * t * (PI * u).sin();
                v(
                    -a.sin() * r * s,
                    0.036 + 0.009 * (t * PI).sin(),
                    s * a.cos() * r,
                )
            });
            m.grid(CREAM, 8, 2, false, |u, t| {
                let (a, b) = (TAU * u).sin_cos();
                let r = if (u * 8.).round() % 2. == 0. {
                    0.071
                } else {
                    0.024
                };
                v(
                    a * r * (1. - t),
                    0.039 + t * 0.009,
                    b * r * (1. - t) - 0.054 * s,
                )
            });
        },
    );
    for d in [-1., 1.] {
        for j in 0..3 {
            let k = j as f32;
            let y = h + 0.063 - k * 0.061;
            let end = 1.73 - 0.43 * k;
            m.grid(BRASS, 5, 2, false, |u, t| {
                let height = y + (t - 0.5) * (0.049 - 0.024 * u) + u * 0.044;
                let x = section(height).0 + 0.009 + 0.012 * (PI * t).sin();
                v(x * s, height, z + d * mix(0.199, end + t * 0.146, u))
            });
        }
    }
}

fn gangway(m: &mut Model, service: Service) {
    // Flexible gangway bellows surround the communicating door.
    for j in 0..4 {
        let z = -8.145 - j as f32 * 0.061;
        for s in [-1., 1.] {
            m.block(
                GASKET,
                v(0.673 * s, 2.131, z),
                v(0.214, 2.174, 0.044),
                0.019,
            );
        }
        m.block(GASKET, v(0., 3.216, z), v(1.559, 0.201, 0.044), 0.018);
    }
    m.block(BLACK, v(0., 2.162, -8.222), v(1.078, 2.096, 0.092), 0.037);
    m.apply(v(0., 2.471, -8.293), Quat::from_rotation_y(PI), |m| {
        surround(
            m,
            BRASS,
            0.413,
            0.469,
            &[
                (0., 0.093, 0.),
                (0.018, 0.079, 0.029),
                (0.038, 0.063, 0.019),
            ],
        );
        match service {
            Service::Sleeper => sleeper::tail_window(m),
            Service::Platform => m.grid(CAB, 1, 1, false, |u, t| {
                v((u - 0.5) * 0.77, (t - 0.5) * 0.874, 0.015)
            }),
        }
        m.block(BRASS, v(0., 0.224, 0.019), v(0.78, 0.025, 0.032), 0.);
        m.block(IRON, v(0., -1.392, 0.), v(1.36, 0.137, 0.209), 0.021);
        m.block(BRASS, v(-0.281, -0.596, 0.), v(0.192, 0.041, 0.077), 0.015);
    });
    for (y, h, mat) in [
        (1.02, 0.028, BRASS),
        (1.85, 0.092, CREAM),
        (1.932, 0.022, BRASS),
        (3.244, 0.061, CREAM),
        (3.324, 0.019, BRASS),
    ] {
        m.block(mat, v(0., y, -8.015), v(2. * section(y).0, h, 0.019), 0.);
    }
    m.block(IRON, v(0., 0.812, -8.02), v(2.745, 0.173, 0.136), 0.032);
    m.block(BLACK, v(0., 0.784, -8.196), v(0.395, 0.218, 0.293), 0.025);
    for s in [-1., 1.] {
        let p = v(1.01 * s, 1.986, -8.118);
        m.rod(BRASS, p, p + 0.911 * V::Y, 0.026, 0.026, 7);
        for h in [0., 0.911] {
            m.rod(
                BRASS,
                p + V::Y * h,
                p + V::Y * h + V::Z * 0.133,
                0.026,
                0.034,
                7,
            );
        }
        m.rod(
            IRON,
            v(s * 0.879, 0.857, -8.058),
            v(s * 0.879, 0.857, -8.33),
            0.09,
            0.118,
            10,
        );
        m.block(
            BLACK,
            v(s * 0.879, 0.857, -8.326),
            v(0.416, 0.261, 0.086),
            0.041,
        );
        let marker = v(1.121 * s, 1.59, -8.027);
        m.apply(marker, Quat::from_rotation_x(-HALF_PI), |m| {
            m.disc(IRON, V::ZERO, 0.132, 0.096, 18);
            m.ring(BRASS, V::Y * 0.074, 0.103, 0.012, 16);
            m.disc(
                surface("opal", 0xff2319, 17, 3).lit(36),
                V::Y * 0.062,
                0.097,
                0.021,
                14,
            );
        });
    }
}

#[derive(Clone, Copy)]
enum Service {
    Sleeper,
    Platform,
}

fn carriage(m: &mut Model, seed: u32, f: Form, service: Service) {
    let paint = surface(
        "coach lacquer",
        match service {
            Service::Sleeper => [0xa31427, 0x166a68, 0x303f75][seed as usize % 3],
            Service::Platform => [0x146355, 0x164354, 0x245453][seed as usize % 3],
        },
        22,
        33,
    );
    let mut rng = Random::new(seed);
    // The curved pilot narrows in three steps. Keep the fittings local:
    // expanding the whole coach to their width blocks the platform.
    m.solid(v(0., 2.08, -0.45), v(3.05, 4.16, 15.91));
    m.solid(v(0., 1.98, 7.74), v(2.60, 3.44, 0.58));
    m.solid(v(0., 1.65, 8.275), v(2.22, 2.70, 0.55));
    m.solid(v(0., 1.30, 8.693), v(1.97, 1.91, 0.39));
    m.solid(v(0., 1.625, 8.88), v(0.54, 0.54, 0.15)); // headlamp
    m.solid(v(0., 0.91, 8.895), v(0.39, 0.24, 0.31)); // coupling
    m.block(GASKET, v(0., 0.961, -0.714), v(2.532, 0.161, 14.559), 0.036);
    m.block(IRON, v(0., 0.676, -0.109), v(2.184, 0.421, 7.016), 0.063);
    for j in 0..4 {
        m.block(
            BLACK,
            v(0., 0.621, -2.83 + j as f32 * 1.773),
            v(2.485, 0.49, 1.654),
            0.042,
        );
    }
    // The pilot ends ahead of the first axle. Keep clearance around
    // the wheels even when the truck tilts independently of the body.
    m.grid(BLACK, 36, 4, false, |u, t| {
        let a = PI * (u - 0.5);
        let y = 0.37 + 0.4 * t;
        let a = a * (0.66 + 0.34 * t);
        nose(y, a, 0.)
    });
    shell(m, paint, 2, SILL, true);
    shell(m, paint, SILL, WINDSCREEN, false);
    shell(m, paint, BROW, EAVES, true);
    shell(m, ROOF, EAVES, PROFILE.len() - 1, true);
    m.block(paint, v(0., 2.535, -7.971), v(2.918, 1.239, 0.069), 0.022);
    m.block(INK, v(0., 2.244, -8.038), v(1.581, 2.358, 0.32), 0.072);
    m.block(IRON, v(0., 2.151, -8.161), v(1.159, 2.11, 0.116), 0.034);
    gangway(m, service);
    let pitch = 1.442;
    for s in [-1., 1.] {
        let side = Quat::from_rotation_y(s * HALF_PI);
        crest(m, s);
        m.solid(v(1.495 * s, 2.68, 6.19), v(0.11, 1.08, 0.39));
        for j in 0..f.repeat {
            let z = -5.847 + j as f32 * pitch;
            let suite = (j + (seed % 8) as i32 + if s > 0. { 3 } else { 0 }) % 8;
            m.apply(v(s * SIDE, 2.549, z), side, |m| match service {
                Service::Sleeper => sleeper::saloon(m, &mut rng, paint, pitch, suite),
                Service::Platform => pullman::saloon(m, paint, pitch, suite),
            });
        }
        for z in [-7.22, 5.59] {
            let root = v(s * (SIDE + 0.025), 2.124, z);
            m.solid(root + v(0.082 * s, -1.319, 0.), v(0.23, 0.48, 1.07)); // boarding steps
            m.solid(root + v(0.055 * s, -0.006, 0.), v(0.21, 2.23, 1.21)); // handles and frame
            match service {
                Service::Sleeper => m.apply(root, side, |m| sleeper::door(m, paint, z > 0.)),
                Service::Platform => m.apply(root, side, |m| pullman::door(m, paint, z > 0.)),
            }
        }
        for j in 0..5 {
            let z = -2.99 + j as f32 * 1.476;
            m.block(IRON, v(s * 1.192, 0.559, z), v(0.161, 0.392, 0.092), 0.);
        }
        m.rod(
            IRON,
            v(s * 1.263, 0.678, -3.487),
            v(s * 1.263, 0.678, 3.42),
            0.036,
            0.036,
            8,
        );
        m.rod(
            COPPER,
            v(s * 1.248, 0.527, -3.487),
            v(s * 1.248, 0.527, 3.42),
            0.022,
            0.022,
            8,
        );
    }
    for z in [-7.682, 7.138] {
        m.block(IRON, v(0., 0.782, z), v(2.13, 0.215, 0.52), 0.041);
    }
    for (h, w, fall, mat) in [
        (0.89, 0.076, 0., IRON),
        (1.014, 0.029, 0., BRASS),
        (1.78, 0.017, 0.52, BRASS),
        (1.861, 0.103, 0.519, CREAM),
        (1.939, 0.029, 0.521, BRASS),
        (3.212, 0.032, 0.0, BRASS),
        (3.309, 0.089, 0.04, CREAM),
        (3.375, 0.03, 0.037, BRASS),
    ] {
        stripe(m, mat, h, w, fall);
    }
    cab(m, paint, service);
    pilot(m);
    crown(m);
}

/// Local meshes for independent instancing. Centre each truck and wheelset
/// on its axle line. Reuse the same solids on the body for the entire car.
pub fn articulated(seed: u32, detail: crate::Detail) -> [crate::Asset; 3] {
    let mut body = Model::default();
    let mut bogie = Model::default();
    let mut wheels = Model::default();
    body.distant = detail == crate::Detail::Far;
    bogie.distant = body.distant;
    // Preserve round treads while simplifying the body and suspension.
    carriage(
        &mut body,
        seed,
        crate::form("train", seed).expect("train recipe"),
        Service::Sleeper,
    );
    truck(&mut bogie);
    wheelset(&mut wheels);
    [body.finish(), bogie.finish(), wheels.finish()]
}

pub(crate) fn train(m: &mut Model, seed: u32, f: Form) {
    carriage(m, seed, f, Service::Platform);
    for z in TRUCKS {
        m.apply(v(0., AXLE, z), Quat::IDENTITY, truck);
        for d in [-JOURNAL, JOURNAL] {
            m.apply(v(0., AXLE, z + d), Quat::IDENTITY, wheelset);
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_train_covers_its_steps_and_coupler_at_both_distances() {
        for service in [Service::Sleeper, Service::Platform] {
            for far in [false, true] {
                let mut m = Model::default();
                m.distant = far;
                let form = crate::form("train", 0).unwrap();
                carriage(&mut m, 0, form, service);
                let mesh = m.finish();
                let mut low = f32::INFINITY;
                let mut high = -low;
                for &[x, y, z, w, h, d] in &mesh.boxes {
                    low = low.min(z - d * 0.5);
                    high = high.max(z + d * 0.5);
                    assert!(
                        x.abs() + w * 0.5 <= form.width * 0.5 && y + h * 0.5 <= form.height + 1e-5
                    );
                }
                assert!(high - low <= form.depth);
                let covered = |p: V| {
                    mesh.boxes.iter().any(|&[x, y, z, w, h, d]| {
                        (p - v(x, y, z))
                            .abs()
                            .cmple(v(w, h, d) * 0.5 + V::splat(1e-5))
                            .all()
                    })
                };
                for part in &mesh.parts {
                    for vertex in &part.vertices {
                        let point = V::from(vertex.position);
                        assert!(covered(point), "{} at {point:?}", part.material);
                    }
                }
                // Keep walking clearance beside the train and outside the coupler.
                assert!(!covered(v(1.64, 0.8, 0.)));
                assert!(!covered(v(0.82, 1., 8.99)));
            }
        }
    }
}
