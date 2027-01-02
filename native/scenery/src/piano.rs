//! A grand, in metres. Local +Z points out of the keyboard. Both the theatre
//! and actor use these marks so the hands and knees follow the instrument.
use crate::model::*;

pub const STAND_Z: f32 = 1.21;
pub const BENCH_Z: f32 = 1.68;
pub const SEAT_Y: f32 = 0.482;
pub const KEY_Y: f32 = 0.745;
pub const KEY_Z: f32 = 0.818;
const WIRE: Finish = surface("strings", 0xeba560, 29, 76);
const FELT: Finish = surface("baize", 0x861a29, 82, 0);

/// Cross sections from the key block to the tail, shared by the bent rim,
/// soundboard, lid and cast plate. Narrow the treble side for shorter strings.
fn rim(t: f32, side: f32) -> V {
    let z = 0.565 - 1.643 * t;
    let round = |u: f32| (1. - u.clamp(0., 1.).powi(2)).sqrt();
    let s = ((t - 0.19) / 0.554).clamp(0., 1.);
    let tail = round((t - 0.67) / 0.33);
    let l = -0.763 + 0.47 * (1. - tail);
    let r = 0.763 - 0.59 * s * s * (3. - 2. * s) - 0.466 * (1. - tail);
    v(mix(l, r, side), 0., z)
}

fn board_inset(m: &mut Model, wood: Finish, y: f32, thick: f32, n: usize, inset: V) {
    let edge = |t, s| rim(t, s) * inset;
    for s in [0., 1.] {
        let h = y + s * thick;
        m.grid(wood, 1, n, false, |u, t| {
            edge(t, if s == 1. { u } else { 1. - u }) + V::Y * h
        });
        m.grid(wood, n, 1, false, |t, u| {
            edge(if s == 1. { t } else { 1. - t }, s) + V::Y * (y + u * thick)
        });
    }
    for t in [0., 1.] {
        m.grid(wood, 1, 1, false, |s, u| {
            edge(t, if t == 0. { s } else { 1. - s }) + V::Y * (y + u * thick)
        });
    }
}

fn board(m: &mut Model, wood: Finish, y: f32, thick: f32, n: usize) {
    board_inset(m, wood, y, thick, n, V::ONE);
}

pub(crate) fn grand(m: &mut Model, seed: u32, f: Form) {
    let shell = surface(
        "lacquer",
        [0x0b0a0c, 0x1a0c0c, 0x0a0f11, 0x0d0d12][seed as usize % 4],
        5,
        0,
    );
    let plate = surface("cast plate", 0xb77e33, 32, 72);
    let spruce = surface("soundboard", 0xb57542, 63, 2);
    let n = if m.distant { 24 } else { 72 };
    let w = f.width * 0.5;
    m.solid(
        v(0., f.solid_height * 0.5, 0.14),
        v(f.width, f.solid_height, 1.38),
    );
    m.solid(v(-0.29, 0.5, -0.741), v(0.92, 1., 0.555));
    board(m, shell, 0.628, 0.065, n);
    // Keep the spruce soundboard inside the lacquer rim so their sides never z-fight.
    board_inset(m, spruce, 0.691, 0.017, n, v(0.965, 1., 0.982));
    for s in [0., 1.] {
        m.grid(shell, n, 1, false, |t, u| {
            rim(if s == 1. { t } else { 1. - t }, s) + V::Y * mix(0.693, 1.002, u)
        });
        m.grid(plate, n, 1, false, |t, u| {
            rim(if s == 0. { t } else { 1. - t }, s) * v(0.952, 1., 0.973)
                + V::Y * mix(0.687, 1., u)
        });
        m.grid(shell, n, 1, false, |t, u| {
            rim(t, s) * v(1. - u * 0.048, 1., 1. - u * 0.027) + V::Y * 1.002
        });
        for (h, r) in [(0.664, 0.008), (0.961, 0.004), (1.0, 0.005)] {
            m.tube(GOLD, 6, n, |t| (rim(t, s) + V::Y * h, r));
        }
    }
    // Three tapered legs, brass shoes and rolling casters.
    for (x, z) in [(-0.682, 0.657), (0.682, 0.657), (-0.348, -0.866)] {
        let p = v(x, 0., z);
        m.turn(
            shell,
            p,
            12,
            &[
                (0.042, 0.095),
                (0.063, 0.51),
                (0.062, 0.56),
                (0.077, 0.606),
                (0.08, 0.66),
            ],
        );
        for (h, r) in [(0.106, 0.048), (0.559, 0.066), (0.611, 0.083)] {
            m.disc(GOLD, p + V::Y * h, r, 0.021, 16);
        }
        m.disc(BRONZE, p + V::Y * 0.071, 0.037, 0.047, 14);
        m.apply(p + V::Y * 0.034, Quat::from_rotation_z(HALF_PI), |m| {
            m.disc(GOLD, V::ZERO, 0.034, 0.061, 16);
            m.disc(INK, V::ZERO, 0.015, 0.063, 12);
        });
    }
    // Spruce, bronze cross-bracing, strings and damper felt.
    for i in 0..5 {
        let x = -0.605 + i as f32 * 0.29;
        let end = if i < 2 {
            -0.961 + i as f32 * 0.03
        } else {
            -0.736 + (i - 2) as f32 * 0.38
        };
        m.rod(
            plate,
            v(x, 0.76, 0.496),
            v(x - 0.035, 0.762, end),
            0.029,
            0.038,
            10,
        );
    }
    let lanes = if m.distant { 16 } else { 74 };
    let bridge_at = |t: f32| {
        let x = mix(-0.684, 0.671, t);
        let end = 0.94 - (t - 0.26).max(0.) * 1.47;
        v(mix(-0.385, x, 0.56), 0., -end)
    };
    let bridge = surface("maple", 0x5c3720, 42, 0);
    // Curved hardwood treble and bass bridges anchoring the string tails to the
    // soundboard so the brass wires never terminate floating in mid-air.
    for (t0, t1, h, segs) in [(0.01_f32, 0.24_f32, 0.841_f32, 8), (0.26, 0.99, 0.806, 20)] {
        for side in [-1., 1.] {
            m.grid(bridge, segs, 1, false, |u, vy| {
                let t = mix(t0, t1, if side > 0. { u } else { 1. - u });
                let q = bridge_at(t);
                v(q.x, mix(0.706, h, vy), q.z + side * 0.015)
            });
        }
        m.grid(bridge, segs, 1, false, |u, vz| {
            let q = bridge_at(mix(t0, t1, u));
            v(q.x, h, q.z + (2. * vz - 1.) * 0.015)
        });
        m.tube(GOLD, 6, segs, |u| {
            (bridge_at(mix(t0, t1, u)) + V::Y * (h + 0.001), 0.0035)
        });
    }
    for j in 0..lanes {
        let t = (j as f32 + 0.5) / lanes as f32;
        let x = mix(-0.684, 0.671, t);
        let h = if j < lanes / 4 { 0.843 } else { 0.808 };
        let p = v(x, h, 0.503);
        let b = bridge_at(t) + V::Y * h;
        m.rod(WIRE, p, b, 0.0015, 0.0015, 4);
        m.disc(STEEL, p, 0.006, 0.029, 6);
    }
    m.block(FELT, v(0., 0.793, 0.411), v(1.43, 0.057, 0.046), 0.003);
    // The prop tip and open lid share the same hinge transform.
    let angle = 0.545 + 0.065 * f.variation;
    let hinge = v(-w, 1.017, 0.);
    let lift = Quat::from_rotation_z(angle);
    m.apply(hinge - lift * hinge, lift, |m| {
        board(m, shell, 1.018, 0.028, n);
        for s in [0., 1.] {
            m.tube(GOLD, 5, n, |t| (rim(t, s) + V::Y * 1.042, 0.004));
        }
        m.block(GOLD, v(0., 1.025, 0.567), v(f.width, 0.005, 0.006), 0.);
    });
    let tip = hinge + lift * v(1.338, 0., 0.243);
    m.rod(shell, v(0.716, 0.788, 0.223), tip, 0.022, 0.016, 10);
    m.oval(GOLD, tip, v(0.034, 0.013, 0.03), 10);
    for z in [-0.391, 0.295] {
        m.rod(
            GOLD,
            hinge + V::Z * z,
            hinge + V::Z * (z + 0.128),
            0.016,
            0.016,
            10,
        );
    }

    m.block(shell, v(0., 0.649, 0.665), v(f.width, 0.103, 0.486), 0.012);
    m.apply(V::Z * (KEY_Z - 0.75), Quat::IDENTITY, |m| {
        m.block(shell, v(0., 0.853, 0.606), v(f.width, 0.265, 0.123), 0.013);
        m.block(GOLD, v(0., 0.661, 0.84), v(1.514, 0.004, 0.004), 0.);
        m.block(FELT, v(0., 0.75, 0.674), v(1.258, 0.029, 0.012), 0.);
        for sign in [-1., 1.] {
            m.block(
                shell,
                v(sign * 0.696, 0.721, 0.72),
                v(0.134, 0.132, 0.24),
                0.014,
            );
            m.disc(GOLD, v(sign * 0.694, 0.788, 0.766), 0.021, 0.003, 16);
        }
        // Twelve-tone pattern begins at A. A real keyboard is 52 ivory and 36 ebony keys.
        let spacing = 0.02366;
        let mut white = 0;
        for i in 0..f.repeat {
            let sharp = matches!((i + 9) % 12, 1 | 3 | 6 | 8 | 10);
            let x = (white as f32 - 26. + if sharp { 0. } else { 0.5 }) * spacing;
            if sharp {
                m.block(
                    INK,
                    v(x, KEY_Y + 0.007, 0.722),
                    v(0.0135, 0.017, 0.093),
                    0.002,
                );
            } else {
                m.block(
                    IVORY,
                    v(x, KEY_Y - 0.013, 0.75),
                    v(spacing - 0.0009, 0.026, 0.15),
                    0.0016,
                );
                white += 1;
            }
        }
        debug_assert_eq!(white, 52);
        // A small gilded lyre below a pair of ivory score leaves.
        for sign in [-1., 1.] {
            m.arc(
                GOLD,
                [
                    v(0., 0.824, 0.671),
                    v(sign * 0.093, 0.857, 0.671),
                    v(sign * 0.012, 0.855, 0.671),
                    v(sign * 0.057, 0.904, 0.671),
                ],
                0.004,
                0.002,
                12,
            );
        }
        for i in -2..=2 {
            let x = i as f32 * 0.0117;
            m.rod(
                GOLD,
                v(x * 0.7, 0.836, 0.671),
                v(x, 0.887, 0.671),
                0.0014,
                0.0014,
                4,
            );
        }
        m.block(GOLD, v(0., 0.888, 0.671), v(0.092, 0.005, 0.006), 0.002);
        m.apply(v(0., 0.961, 0.594), Quat::from_rotation_x(-0.31), |m| {
            m.block(shell, v(0., 0.115, 0.), v(0.638, 0.239, 0.026), 0.012);
            m.block(GOLD, v(0., 0.004, 0.02), v(0.645, 0.009, 0.054), 0.003);
            for s in [-1., 1.] {
                let paper = surface("paper", 0xecdabb, 77, 0);
                m.apply(v(0., 0.014, 0.03), Quat::from_rotation_y(s * 0.066), |m| {
                    m.block(
                        paper,
                        v(s * 0.106, 0.127, 0.),
                        v(0.211, 0.254, 0.005),
                        0.002,
                    );
                    for y in 0..6 {
                        let h = 0.028 + y as f32 * 0.035;
                        for line in 0..5 {
                            m.block(
                                BRONZE,
                                v(s * 0.105, h + line as f32 * 0.003, 0.003),
                                v(0.184, 0.0008, 0.0005),
                                0.,
                            );
                        }
                        if !m.distant {
                            // Measure bar lines, clef head and beamed waltz notes so
                            // the open score reads as printed music rather than blank staves.
                            for bar in 0..5 {
                                let bx = s * 0.105 - 0.092 + bar as f32 * 0.046;
                                m.block(
                                    INK,
                                    v(bx, h + 0.006, 0.0032),
                                    v(0.0009, 0.013, 0.0005),
                                    0.,
                                );
                            }
                            m.block(
                                INK,
                                v(s * 0.105 - 0.086, h + 0.0065, 0.0033),
                                v(0.0034, 0.012, 0.0005),
                                0.0006,
                            );
                            let page_off = if s < 0. { 0usize } else { 19usize };
                            for m_idx in 0..4 {
                                let base_x = s * 0.105 - 0.077 + m_idx as f32 * 0.046;
                                let mut prev_top: Option<V> = None;
                                for beat in 0..3 {
                                    let k = y * 13 + m_idx * 5 + beat * 3 + page_off;
                                    let step = ((k * 7 + (k / 3) * 5) % 9) as f32;
                                    let nx = base_x + beat as f32 * 0.0115;
                                    let ny = h + step * 0.0015;
                                    m.block(
                                        INK,
                                        v(nx, ny, 0.0034),
                                        v(0.0032, 0.0022, 0.0005),
                                        0.0005,
                                    );
                                    let dir = if step > 4. { -1. } else { 1. };
                                    let stem_x = nx + dir * 0.0013;
                                    let tip_y = ny + dir * 0.0085;
                                    m.block(
                                        INK,
                                        v(stem_x, (ny + tip_y) * 0.5, 0.0033),
                                        v(0.0008, 0.0085, 0.0005),
                                        0.,
                                    );
                                    if beat == 1 {
                                        prev_top = Some(v(stem_x, tip_y, 0.0034));
                                    } else if beat == 2
                                        && let Some(a) = prev_top
                                        && (a.y - tip_y).abs() < 0.008
                                    {
                                        m.rod(INK, a, v(stem_x, tip_y, 0.0034), 0.0009, 0.0009, 4);
                                    }
                                }
                            }
                        }
                    }
                    if !m.distant && s < 0. {
                        frontispiece(m);
                    }
                });
            }
        });
    });
    // Pedal lyre, braces and three pedals.
    for s in [-1., 1.] {
        m.block(
            shell,
            v(s * 0.084, 0.371, 0.52),
            v(0.045, 0.53, 0.053),
            0.008,
        );
        m.rod(
            GOLD,
            v(s * 0.072, 0.105, 0.532),
            v(s * 0.079, 0.597, 0.136),
            0.008,
            0.008,
            8,
        );
    }
    m.block(shell, v(0., 0.106, 0.521), v(0.254, 0.086, 0.109), 0.012);
    for i in -1..=1 {
        let x = i as f32 * 0.063;
        m.rod(
            GOLD,
            v(x, 0.123, 0.561),
            v(x, 0.598, 0.561),
            0.005,
            0.005,
            6,
        );
        m.oval(GOLD, v(x, 0.087, 0.63), v(0.018, 0.012, 0.091), 10);
    }
    let hide = surface("tufted leather", 0x32162b, 44, 5);
    m.solid(v(0., SEAT_Y * 0.5, BENCH_Z), v(0.706, SEAT_Y, 0.24));
    m.block(
        shell,
        v(0., 0.351, BENCH_Z - 0.019),
        v(0.698, 0.088, 0.36),
        0.014,
    );
    m.block(
        hide,
        v(0., 0.431, BENCH_Z - 0.019),
        v(0.719, 0.102, 0.388),
        0.043,
    );
    for x in -2..=2 {
        for z in [-0.069, 0.069] {
            m.oval(
                BRONZE,
                v(0.13 * x as f32, SEAT_Y, BENCH_Z + z),
                v(0.009, 0.002, 0.009),
                8,
            );
        }
    }
    for s in [-1., 1.] {
        for t in [-1., 1.] {
            let x = s * 0.306;
            let z = BENCH_Z + t * 0.122;
            m.block(shell, v(x, 0.172, z), v(0.055, 0.34, 0.055), 0.005);
            m.block(GOLD, v(x, 0.049, z), v(0.056, 0.036, 0.056), 0.005);
        }
        m.rod(
            GOLD,
            v(s * 0.343, 0.353, BENCH_Z),
            v(s * 0.37, 0.353, BENCH_Z),
            0.029,
            0.029,
            16,
        );
    }
}

/// The same cut type as the banquet menu. The music is the house waltz.
fn frontispiece(m: &mut Model) {
    crate::tabletop::imprint(m, "non, rien de rien", 0.022, |x, y| {
        v(x - 0.105, 0.226 + y, 0.0029)
    });
    // A publisher's plate number, 528 · 491, picked out between two rules.
    // The book font has no figures. Engrave these with a fine, flat nib.
    for side in [-1., 1.] {
        m.block(
            BRONZE,
            v(-0.105 + side * 0.030, 0.226, 0.0028),
            v(0.021, 0.0005, 0.0003),
            0.,
        );
    }
    let figures: &[&[(i8, i8)]] = &[
        &[
            (3, 4),
            (-2, 4),
            (-3, 0),
            (1, 0),
            (3, -1),
            (3, -3),
            (1, -4),
            (-2, -4),
            (-3, -3),
        ],
        &[
            (-3, 2),
            (-2, 4),
            (1, 4),
            (3, 3),
            (3, 1),
            (-3, -4),
            (3, -4),
            (3, -3),
        ],
        &[
            (0, 0),
            (-3, 2),
            (-2, 4),
            (2, 4),
            (3, 2),
            (-3, -2),
            (-2, -4),
            (2, -4),
            (3, -2),
            (0, 0),
        ],
        &[(-1, 0), (1, 0)],
        &[(1, -4), (1, 4), (-3, -1), (3, -1)],
        &[
            (-2, -4),
            (1, -3),
            (3, 0),
            (3, 3),
            (1, 4),
            (-2, 4),
            (-3, 2),
            (-2, 0),
            (2, 0),
        ],
        &[(-2, 2), (0, 4), (0, -4), (-2, -4), (2, -4)],
    ];
    for (i, figure) in figures.iter().enumerate() {
        let pos = |(x, y): (i8, i8)| {
            v(
                -0.105 + (i as f32 - 3.) * 0.0046 + f32::from(x) * 0.0005,
                0.226 + f32::from(y) * 0.00068,
                0.0029,
            )
        };
        for line in figure.windows(2) {
            let a = pos(line[0]);
            let b = pos(line[1]);
            let nib = (b - a).normalize().cross(V::Z) * 0.00031;
            m.grid(INK, 1, 1, false, |u, t| a.lerp(b, t) + nib * (2. * u - 1.));
        }
    }
}
