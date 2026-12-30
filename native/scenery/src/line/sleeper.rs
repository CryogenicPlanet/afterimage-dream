//! Glazing and furnishings for the moving sleeper. In a side bay +Z is
//! out through the pane, X runs along the car and Y=0 is window centre.
use super::*;

pub(super) const SCREEN: Finish = surface("coach glass", 0x486a88, 18, 18).alpha(24);
const NIGHT: Finish = surface("coach glass", 0x558396, 14, 27).alpha(42);
const MICA: Finish = surface("opal", 0xffb25b, 39, 4).lit(14);
const MAPLE: Finish = surface("oak", 0xce7545, 45, 10).lit(4);
const WALNUT: Finish = surface("walnut", 0x783927, 34, 12).lit(2);
const PATINA: Finish = surface("coach metal", 0xcf8041, 31, 74).lit(3);

// A single sheet per opening. A shallow crown moves the coach material's
// world-space reflections across the pane as it goes past the camera.
fn pane(m: &mut Model, mat: Finish, w: f32, h: f32, z: f32) {
    let (cols, rows) = if m.distant { (3, 2) } else { (5, 4) };
    m.grid(mat, cols, rows, false, |u, t| {
        let x = 2. * u - 1.;
        let y = 2. * t - 1.;
        v(
            w * x,
            h * y,
            z + 0.016 * (1. - x * x) * (1. - y * y) + 0.005 * x * y,
        )
    });
}

// Reeded, back-lit privacy glass in the inner doors and cab partition.
fn reeded(m: &mut Model, w: f32, h: f32) {
    let amber = surface("brocade", 0xe99b51, 42, 5).lit(6);
    m.grid(amber, 40, 1, false, |u, t| {
        v(
            (2. * u - 1.) * w,
            (2. * t - 1.) * h,
            0.009 * (u * 10. * TAU).cos(),
        )
    });
    for s in [-1., 1.] {
        m.block(
            PATINA,
            v(s * (w - 0.039), 0., 0.014),
            v(0.013, 2. * h, 0.016),
            0.,
        );
    }
}

pub(super) fn tail_window(m: &mut Model) {
    reeded(m, 0.379, 0.436);
    pane(m, NIGHT, 0.381, 0.435, 0.024);
}

// Both skins of the door and the car side have an actual cutout. Join
// their outer outlines to the same rounded hole around the recessed glass.
pub(super) fn door(m: &mut Model, paint: Finish, front: bool) {
    let aperture = |u| outline(u, 0.407, 0.486, 0.18) + V::Y * 0.441;
    // The forward end of the inner car skin meets the curved nose here.
    let front_edge = SHOULDER - m.origin.z;
    let dir = m.angle.mul_vec3(V::X).z.signum();
    for (mat, w, h, y, r, d) in [
        (paint, 0.7425, 0.6215, 0.427, 0., -0.030),
        (GASKET, 0.6125, 1.1565, 0., 0.022, 0.),
        (paint, 0.542, 1.086, 0., 0.022, 0.053),
    ] {
        m.grid(
            mat,
            if m.distant || d > 0. { 32 } else { 16 },
            1,
            true,
            |u, t| {
                let mut rim = outline(u, w, h, r) + V::Y * y;
                if d < 0. {
                    rim.x = dir * (dir * rim.x).min(front_edge);
                }
                rim.lerp(aperture(u), t) + V::Z * d
            },
        );
    }
    surround(
        m,
        GASKET,
        0.6125,
        1.1565,
        &[(0., 0.022, -0.111), (0., 0.022, 0.)],
    );
    surround(
        m,
        paint,
        0.5565,
        1.1005,
        &[
            (0., 0.027, -0.018),
            (0., 0.027, 0.039),
            (0.0145, 0.022, 0.053),
        ],
    );
    door_fittings(m);
    m.apply(V::Y * 0.441, Quat::IDENTITY, |m| {
        surround(
            m,
            BRASS,
            0.407,
            0.486,
            &[
                (0., 0.18, 0.053),
                (0.013, 0.167, 0.087),
                (0.047, 0.133, 0.084),
                (0.054, 0.126, 0.062),
            ],
        );
        surround(
            m,
            IRON,
            0.407,
            0.486,
            &[(0.054, 0.126, 0.062), (0.064, 0.116, -0.013)],
        );
        pane(m, NIGHT, 0.353, 0.432, -0.007);
        // Brass guard across a walnut-lined vestibule, with a lit inner door.
        m.grid(WALNUT, 1, 1, false, |u, t| {
            v(1.21 * (u - 0.5), 1.38 * (t - 0.5), -0.96)
        });
        m.block(MAPLE, v(0., 0.574, -0.49), v(1.21, 0.045, 1.), 0.);
        m.block(WALNUT, v(0., -0.535, -0.49), v(1.21, 0.065, 1.), 0.);
        let off = if front { -0.086 } else { 0.086 };
        m.apply(v(off, 0.028, -0.93), Quat::IDENTITY, |m| {
            reeded(m, 0.24, 0.405);
            surround(
                m,
                PATINA,
                0.273,
                0.44,
                &[(0., 0.108, 0.), (0.026, 0.082, 0.036)],
            );
            m.block(BRASS, v(0., 0.21, 0.032), v(0.498, 0.024, 0.029), 0.);
        });
        for s in [-1., 1.] {
            m.block(WALNUT, v(s * 0.575, 0., -0.48), v(0.045, 1.14, 0.996), 0.);
            m.grid(MAPLE, 1, 1, false, |u, t| {
                v(0.542 * s, 0.91 * (t - 0.5), -0.46 + 0.72 * s * (u - 0.5))
            });
            m.rod(
                BRASS,
                v(0.273 * s, -0.414, -0.142),
                v(0.273 * s, 0.565, -0.142),
                0.017,
                0.017,
                8,
            );
            if !m.distant {
                m.rod(
                    PATINA,
                    v(0.49 * s, -0.504, -0.66),
                    v(0.49 * s, 0.559, -0.66),
                    0.028,
                    0.028,
                    7,
                );
                let p = v(0.501 * s, 0.123, -0.393);
                m.rod(BRASS, p, p + V::X * (s * 0.06), 0.053, 0.073, 7);
                m.turn(
                    MICA,
                    p,
                    8,
                    &[
                        (0.032, -0.076),
                        (0.058, -0.042),
                        (0.058, 0.088),
                        (0.045, 0.119),
                    ],
                );
                m.rod(BRASS, p + V::Y * 0.087, p + V::Y * 0.101, 0.061, 0.059, 8);
            }
        }
        m.rod(
            BRASS,
            v(-0.273, -0.151, -0.126),
            v(0.273, -0.151, -0.126),
            0.021,
            0.021,
            8,
        );
        m.block(PATINA, v(0., -0.407, -0.111), v(0.651, 0.039, 0.191), 0.);
        m.block(MAPLE, v(0., -0.205, -0.942), v(0.701, 0.064, 0.11), 0.);
    });
}

pub(super) fn controls(m: &mut Model) {
    // A lit communicating door silhouettes the driver's chair. Low coves
    // on the bulkhead stay visible from the street beneath the raked glass.
    m.block(WALNUT, v(0., 2.623, 6.124), v(2.89, 1.31, 0.105), 0.);
    m.block(WOOD, v(0., 2.118, 6.97), v(2.13, 0.15, 1.5), 0.);
    m.grid(WALNUT, 32, 1, false, |u, t| {
        let rim = nose(3.185, (u - 0.5) * PI, -0.021);
        rim.with_z(mix(6.162, rim.z, t))
    });
    m.apply(v(-0.101, 2.72, 6.237), Quat::IDENTITY, |m| {
        reeded(m, 0.274, 0.385);
        surround(
            m,
            BRASS,
            0.314,
            0.423,
            &[
                (0., 0.172, 0.),
                (0.026, 0.146, 0.032),
                (0.039, 0.133, 0.018),
            ],
        );
        m.block(PATINA, v(0., 0.142, 0.031), v(0.569, 0.028, 0.027), 0.);
    });
    for s in [-1., 1.] {
        m.grid(MAPLE, 1, 1, false, |u, t| {
            v(
                0.888 * s + 0.816 * (u - 0.5),
                2.635 + 0.876 * (t - 0.5),
                6.218,
            )
        });
        m.block(
            WALNUT,
            v(0.888 * s, 2.982, 6.227),
            v(0.816, 0.031, 0.041),
            0.,
        );
        for x in [0.478, 1.296] {
            m.block(PATINA, v(x * s, 2.652, 6.218), v(0.027, 1.04, 0.061), 0.);
        }
        m.block(
            BRASS,
            v(0.857 * s, 3.084, 6.264),
            v(0.937, 0.068, 0.132),
            0.,
        );
        m.block(MICA, v(0.856 * s, 3.042, 6.267), v(0.846, 0.042, 0.084), 0.);
        m.rod(
            BRASS,
            v(s * 1.249, 2.317, 6.493),
            v(s * 1.249, 3.185, 6.493),
            0.025,
            0.025,
            8,
        );
    }
    seat(m, v(0.574, 2.198, 6.545), 0., 0.55, 0.713, MOHAIR);
    seat(m, v(-0.684, 2.198, 6.545), 0., 0.517, 0.506, DAMASK);
    // Follow the nose around the windscreen instead of a flat desk. The
    // binnacle and brake handle sit forward of the chair, above the sill.
    let console = |u: f32, t: f32| {
        let a = 2.97 * (u - 0.5);
        let depth = 0.215 + 0.593 * a.cos().powi(4);
        nose(2.32, a, -mix(0.115, depth, t))
    };
    m.grid(WALNUT, 24, 1, false, console);
    for t in [0., 1.] {
        m.grid(LEATHER, 24, 1, false, |u, h| {
            console(u, t) - V::Y * (0.305 * h)
        });
        m.grid(PATINA, 24, 1, false, |u, k| {
            console(u, t) + V::Y * (0.013 * k)
        });
    }
    m.block(BLACK, v(0.513, 2.39, 7.522), v(0.722, 0.173, 0.321), 0.065);
    if !m.distant {
        for i in 0..3 {
            let p = v(-0.459 - i as f32 * 0.113, 2.318, 7.59);
            m.rod(BRASS, p, p + V::Y * 0.063, 0.043, 0.038, 8);
            m.rod(
                if i == 0 { MICA } else { DAMASK },
                p + V::Y * 0.063,
                p + V::Y * 0.089,
                0.034,
                0.03,
                8,
            );
        }
    }
    m.block(PATINA, v(0.513, 2.393, 7.681), v(0.605, 0.024, 0.015), 0.);
    for j in 0..4 {
        let p = v(0.329 + 0.123 * j as f32, 2.473, 7.456);
        m.rod(
            if j == 0 { LAMP } else { MICA },
            p,
            p + V::Y * 0.019,
            0.024,
            0.024,
            8,
        );
    }
    m.apply(v(0.587, 2.569, 7.215), Quat::from_rotation_x(-0.83), |m| {
        m.ring(LEATHER, V::ZERO, 0.173, 0.024, 20);
        m.rod(BRASS, -V::Y * 0.443, V::Y * 0.038, 0.047, 0.033, 10);
        for j in 0..3 {
            m.rod(
                PATINA,
                V::ZERO,
                radial(TAU * j as f32 / 3.) * 0.17,
                0.021,
                0.009,
                6,
            );
        }
    });
    let foot = v(-0.295, 2.319, 7.603);
    m.turn(
        BRASS,
        foot,
        10,
        &[(0.117, 0.), (0.083, 0.064), (0.051, 0.078)],
    );
    let grip = foot + v(-0.112, 0.243, -0.069);
    m.rod(IRON, foot, grip, 0.033, 0.017, 7);
    m.oval(MOHAIR, grip, v(0.093, 0.044, 0.05), 8);
}

const DAMASK: Finish = surface("brocade", 0x346161, 64, 3);
const INDIGO: Finish = surface("brocade", 0x354567, 56, 4);
const VELLUM: Finish = surface("brocade", 0xffcd89, 58, 2);
const MOHAIR: Finish = surface("brocade", 0x782836, 55, 3);

fn drapes(m: &mut Model, rng: &mut Random, suite: i32, quiet: bool) {
    let fabric = match suite {
        3 => INDIGO,
        7 => surface("brocade", 0x583149, 61, 2),
        0 | 4 => DAMASK,
        _ => VELVET,
    };
    for s in [-1., 1.] {
        let spread = rng.span(0.302, 0.442);
        let pinch = rng.span(0.23, 0.48);
        let edge = |t: f32| {
            let bow = (t - pinch).powi(2);
            if quiet {
                let drift = if suite == 3 { 0.092 } else { -0.144 };
                drift + s * (0.173 - 0.249 * bow - 0.057 * t).max(0.022)
            } else {
                s * (spread + 0.075 - 0.432 * bow - 0.065 * t)
            }
        };
        let fold = |u: f32, t: f32| {
            let wave = (if quiet { 4. } else { 3. }) * u * TAU
                + 1.57 * (t - pinch)
                + 0.31 * (u * 9.).sin();
            v(
                mix(edge(t), 0.64 * s, u),
                t - 0.434,
                -0.136 + wave.cos() * (0.019 + 0.04 * (t - pinch).abs()) - 0.036 * u,
            )
        };
        m.grid(
            fabric,
            if quiet { 16 } else { 12 },
            if m.distant { 3 } else { 4 },
            false,
            fold,
        );
        if m.distant {
            continue;
        }
        m.grid(if quiet { COPPER } else { LINING }, 1, 4, false, |u, t| {
            fold(0., t) + v(0.014 * u * s, 0., 0.004)
        });
        if !quiet {
            let at = fold(0., pinch);
            m.grid(PATINA, 4, 1, false, |u, t| {
                at + v(
                    (0.619 * s - at.x) * u,
                    0.032 * (t - 0.5) - 0.021 * (PI * u).sin(),
                    0.023 * (PI * u).sin() + 0.021,
                )
            });
            m.turn(
                BRASS,
                at + V::Z * 0.022,
                6,
                &[
                    (0.019, -0.111),
                    (0.009, -0.054),
                    (0.014, -0.039),
                    (0.005, -0.012),
                ],
            );
        }
    }
}

// A continuous channelled back, rolled at the shoulders and piped in silk.
fn seat(m: &mut Model, p: V, angle: f32, width: f32, height: f32, mat: Finish) {
    m.apply(p, Quat::from_rotation_y(angle), |m| {
        let cushion = |u: f32, t: f32| {
            let x = u * 2. - 1.;
            let flute = 0.016 * (u * 4. * TAU).cos();
            v(
                x * width * 0.5,
                t * (height - 0.148 * x.powi(4)),
                0.102 * x * x + flute + 0.05 * (t * PI).sin() - 0.084 * t,
            )
        };
        let rows = if m.distant { 2 } else { 3 };
        m.grid(mat, 16, rows, false, cushion);
        m.grid(mat, 16, 1, false, |u, t| cushion(u, 1.) - V::Z * (0.08 * t));
        for side in [0., 1.] {
            m.grid(mat, rows, 1, false, |u, t| {
                cushion(side, u) - V::Z * (0.08 * (if side == 0. { t } else { 1. - t }))
            });
        }
        if !m.distant {
            for j in 0..4 {
                m.grid(LEATHER, 1, rows, false, |u, t| {
                    let channel = (j as f32 + 0.5) / 4.;
                    cushion(channel, t) + v(0.009 * (u - 0.5), 0., 0.003)
                });
            }
            m.grid(LINING, 16, 1, false, |u, t| {
                cushion(u, 1.) + v(0., -0.014 * t, 0.006 + 0.013 * t)
            });
        }
        m.block(mat, v(0., 0.031, 0.225), v(width, 0.112, 0.47), 0.);
    });
}

fn reading_lamp(m: &mut Model, base: V, opal: bool) {
    let stem = if opal { 0.281 } else { 0.206 };
    m.turn(
        BRASS,
        base,
        10,
        &[
            (0.092, 0.),
            (0.082, 0.018),
            (0.026, 0.03),
            (0.012, 0.074),
            (0.012, stem),
            (0.04, stem + 0.018),
        ],
    );
    let lip = base + V::Y * stem;
    if opal {
        m.turn(
            LAMP,
            lip,
            14,
            &[
                (0.016, 0.),
                (0.121, 0.009),
                (0.125, 0.036),
                (0.107, 0.08),
                (0.064, 0.118),
                (0.012, 0.131),
            ],
        );
        m.rod(PATINA, lip, lip + V::Y * 0.012, 0.127, 0.127, 14);
        m.rod(
            PATINA,
            lip + V::Y * 0.124,
            lip + V::Y * 0.151,
            0.028,
            0.011,
            8,
        );
    } else {
        let shade = surface("opal", 0xff8042, 46, 2).lit(13);
        m.grid(shade, 36, 1, true, |u, t| {
            lip + radial(TAU * u) * (0.131 + 0.011 * (TAU * u * 18.).cos() - 0.047 * t)
                + V::Y * (0.142 * t)
        });
        m.rod(LAMP, lip, lip + V::Y * 0.012, 0.133, 0.133, 16);
        m.rod(
            PATINA,
            lip + V::Y * 0.132,
            lip + V::Y * 0.144,
            0.093,
            0.088,
            16,
        );
    }
}

fn table(m: &mut Model, x: f32, suite: i32) {
    let p = v(x, -0.289, -0.313);
    m.block(WALNUT, v(0., -0.332, -0.492), v(0.761, 0.071, 0.745), 0.);
    m.block(MAPLE, v(0., -0.299, -0.492), v(0.764, 0.021, 0.749), 0.);
    m.block(PATINA, v(0., -0.316, -0.111), v(0.758, 0.014, 0.016), 0.);
    reading_lamp(m, p, matches!(suite, 1 | 5));
    if m.distant {
        return;
    }
    let p = v(-x * 0.8, -0.288, -0.417);
    if suite == 1 {
        m.turn(
            VELLUM,
            p,
            12,
            &[
                (0.036, 0.),
                (0.121, 0.012),
                (0.12, 0.023),
                (0.039, 0.014),
                (0.064, 0.092),
                (0.067, 0.108),
            ],
        );
        m.rod(PATINA, p + V::Y * 0.094, p + V::Y * 0.102, 0.068, 0.069, 12);
        m.apply(
            p + v(0.065, 0.063, 0.),
            Quat::from_rotation_x(HALF_PI),
            |m| {
                m.ring(VELLUM, V::ZERO, 0.033, 0.008, 8);
            },
        );
    } else if suite == 2 {
        for j in 0..3 {
            let q = p + V::Y * (0.019 + j as f32 * 0.04);
            m.apply(q, Quat::from_rotation_y(0.21 * j as f32 - 0.23), |m| {
                m.block(
                    if j == 1 { DAMASK } else { LEATHER },
                    V::ZERO,
                    v(0.245, 0.041, 0.162),
                    0.,
                );
                m.block(SILK, v(0., 0., 0.081), v(0.226, 0.027, 0.006), 0.);
            });
        }
    } else {
        m.turn(
            BRASS,
            p,
            9,
            &[(0.042, 0.), (0.058, 0.067), (0.027, 0.133), (0.034, 0.157)],
        );
        for i in 0..5 {
            let tip =
                p + radial(2.4 * i as f32) * (0.024 * i as f32) + V::Y * (0.342 - 0.021 * i as f32);
            m.rod(DAMASK, p + V::Y * 0.113, tip, 0.005, 0.003, 5);
            let petal = if i % 2 == 0 { VELVET } else { VELLUM };
            m.grid(petal, 10, 3, true, |u, t| {
                let radius = 0.044 * (t * 2.35).sin();
                tip + radial(u * TAU) * radius
                    + V::Y * (0.066 * t - 0.031 + 0.009 * t * (5. * TAU * u).cos())
            });
            m.grid(DAMASK, 2, 1, false, |u, t| {
                tip - V::Y * 0.039
                    + radial(i as f32 * 2.4) * u * 0.076
                    + V::Y * (0.032 * u + 0.048 * (t - 0.5) * (PI * u).sin())
            });
        }
    }
}

// A coved return catches the interior light just below the glass.
fn sill(m: &mut Model, light: f32, reading: bool, quiet: bool) {
    m.block(WALNUT, v(0., -0.43, -0.204), v(1.19, 0.146, 0.194), 0.);
    // The reflection narrows toward the jambs. The reading lamp comes
    // closer to the glass than the side sconces.
    let reflection = |u: f32| {
        let x = 1.131 * (u - 0.5);
        let spread = if reading { 0.049 } else { 0.032 };
        spread / (1. + 12. * (x - light).powi(2))
    };
    let edge = |u: f32| v(1.131 * (u - 0.5), -0.347 - reflection(u), -0.063);
    let n = if m.distant || quiet { 3 } else { 8 };
    m.grid(if quiet { WOOD } else { MAPLE }, n, 1, false, |u, t| {
        v(1.131 * (u - 0.5), -0.454, -0.055).lerp(edge(u), t)
    });
    let lip = if quiet {
        WOOD
    } else {
        surface("brocade", 0xe3914d, 42, 9).lit(3)
    };
    m.grid(lip, n, 1, false, |u, t| {
        edge(u).lerp(v(1.131 * (u - 0.5), -0.357, -0.115), t)
    });
}

fn pillow(m: &mut Model, p: V, s: f32) {
    m.apply(p, Quat::from_rotation_z(-0.263 * s), |m| {
        let face = |u: f32, t: f32| {
            let (a, b) = (u * TAU).sin_cos();
            v(
                0.183 * round(a, 0.47) * t,
                0.117 * round(b, 0.47) * t,
                0.036 * (PI * t).sin() + 0.036 * (1. - t) - 0.024 * t * (u * 4. * TAU).cos(),
            )
        };
        m.grid(LINING, 16, 3, true, face);
        m.grid(COPPER, 16, 1, true, |u, t| face(u, 1.) - V::Z * (0.057 * t));
        m.grid(SILK, 16, 1, true, |u, t| {
            face(u, 1. - 0.067 * t) + V::Z * 0.003
        });
    });
}

// A side bracket catches the eye looking down the car, while suspended
// globes and the low reading lamps play at different heights.
fn sconce(m: &mut Model, suite: i32, x: f32) {
    let pendant = suite == 0;
    let p = if pendant {
        v(x, 0.157, -0.409)
    } else {
        v(x, 0.083, -0.524)
    };
    let a = if pendant {
        p.with_y(0.526)
    } else {
        p.with_x(-0.686)
    };
    if pendant {
        m.rod(PATINA, a, p + V::Y * 0.107, 0.019, 0.012, 8);
        m.turn(
            BRASS,
            p,
            9,
            &[(0.069, 0.083), (0.05, 0.112), (0.016, 0.139)],
        );
        m.oval(MICA, p, v(0.113, 0.109, 0.113), 12);
    } else {
        m.rod(BRASS, a, p, 0.04, 0.017, 8);
        m.turn(
            PATINA,
            p,
            9,
            &[(0.026, -0.051), (0.081, 0.007), (0.082, 0.026)],
        );
        m.turn(
            MICA,
            p,
            10,
            &[(0.07, 0.025), (0.094, 0.136), (0.087, 0.168), (0., 0.17)],
        );
        m.rod(PATINA, p + V::Y * 0.135, p + V::Y * 0.15, 0.097, 0.097, 10);
    }
}

fn landscape(m: &mut Model) {
    m.block(WALNUT, v(0., 0.196, -1.176), v(0.61, 0.345, 0.042), 0.);
    m.block(PATINA, v(0., 0.196, -1.151), v(0.577, 0.313, 0.012), 0.);
    m.block(LINING, v(0., 0.196, -1.142), v(0.537, 0.276, 0.011), 0.);
    for (d, mat) in [(0., INDIGO), (0.051, LEATHER)] {
        m.grid(mat, 14, 1, false, |u, t| {
            let ridge = (u * 23.).cos() * 0.018 + (u * 10.2 + d * 58.).sin() * 0.039;
            v(
                0.532 * (u - 0.5),
                0.059 + t * (0.161 + ridge - d),
                -1.132 + d * 0.1,
            )
        });
    }
    m.grid(VELLUM, 12, 1, true, |u, t| {
        let (a, b) = (u * TAU).sin_cos();
        v(-0.131 + 0.043 * t * a, 0.251 + 0.043 * t * b, -1.13)
    });
}

pub(super) fn saloon(m: &mut Model, rng: &mut Random, paint: Finish, pitch: f32, suite: i32) {
    let quiet = matches!(suite, 3 | 7);
    let (w, h) = (0.637, 0.517);
    surround(
        m,
        paint,
        w,
        h,
        &[(w - 0.5 * pitch, 0., 0.), (0., 0.161, 0.)],
    );
    window_frame(m, w, h);
    m.apply(-V::Y * 0.081, Quat::IDENTITY, |m| {
        pane(
            m,
            if quiet { NIGHT } else { PANE },
            w - 0.061,
            0.376,
            -0.039,
        );
    });
    m.grid(NIGHT, 5, 1, false, |u, t| {
        v(
            (w - 0.061) * (2. * u - 1.),
            0.295 + 0.16 * t,
            -0.04 - 0.012 * t + 0.006 * (PI * u).sin(),
        )
    });
    m.block(
        BRASS,
        v(0., h - 0.222, 0.),
        v(2. * w - 0.113, 0.023, 0.034),
        0.,
    );
    drapes(m, rng, suite, quiet);
    let reading = matches!(suite, 1 | 2 | 5);
    let light = match suite {
        0 => -0.206,
        4 | 6 => -0.421,
        1 | 2 | 5 => (if suite == 1 { 0.168 } else { -0.157 }) + rng.span(-0.029, 0.029),
        _ => 0.,
    };
    sill(m, light, reading, quiet);
    let lining = match suite {
        3 | 7 => WALNUT,
        0 | 1 | 6 => LINING,
        _ => MAPLE,
    };
    // Only the room-facing side of a partition is ever visible.
    let half = pitch * 0.5 - 0.038;
    m.grid(lining, 1, 1, false, |u, t| {
        v(half * (2. * u - 1.), t - 0.434, -1.193)
    });
    for s in [-1., 1.] {
        m.grid(lining, 1, 1, false, |u, t| {
            v(half * s, t - 0.434, -0.597 + 1.192 * s * (u - 0.5))
        });
        m.grid(if s < 0. { WALNUT } else { lining }, 1, 1, false, |u, t| {
            // Finish the deck inside the wooden sill, clear of the glass.
            let z = if s < 0. {
                mix(-0.18, -1.193, t)
            } else {
                mix(-1.193, -0.001, t)
            };
            v(half * (2. * u - 1.), 0.06 + s * 0.466, z)
        });
        if !m.distant {
            m.grid(PATINA, 1, 1, false, |u, t| {
                v((0.351 + 0.018 * u) * s, t - 0.436, -1.168)
            });
            m.block(
                WALNUT,
                v(0.404 * s, 0.04, -1.142),
                v(0.067, 0.924, 0.103),
                0.,
            );
        }
    }
    if quiet {
        // Beds made up for the night. Keep the curtains almost drawn,
        // with light caught on the pillow through a narrow opening.
        m.block(INDIGO, v(0., -0.293, -0.716), v(1.296, 0.255, 0.802), 0.);
        m.block(DAMASK, v(0., -0.231, -0.312), v(1.287, 0.052, 0.019), 0.);
        let x = if suite == 3 { 0.19 } else { -0.194 };
        m.oval(LINING, v(x, -0.171, -0.501), v(0.354, 0.103, 0.172), 10);
        m.block(MAPLE, v(0., 0.207, -1.164), v(1.29, 0.065, 0.062), 0.);
        for s in [-1., 1.] {
            m.block(
                MAPLE,
                v(0.663 * s, 0.095, -0.667),
                v(0.034, 0.379, 0.457),
                0.,
            );
            m.block(
                PATINA,
                v(0.643 * s, 0.261, -0.667),
                v(0.025, 0.019, 0.471),
                0.,
            );
        }
        m.block(WOOD, v(0., 0.264, -1.136), v(1.307, 0.045, 0.092), 0.);
        return;
    }
    if !reading {
        seat(
            m,
            v(0., -0.406, -1.032),
            0.,
            1.239,
            if suite == 0 { 0.417 } else { 0.461 },
            if suite == 4 { DAMASK } else { MOHAIR },
        );
        sconce(m, suite, light);
        if suite == 6 && !m.distant {
            m.grid(LINING, 16, 3, false, |u, t| {
                v(
                    1.302 * (u - 0.5),
                    0.504 - 0.261 * t + 0.031 * t * (6. * PI * u).cos(),
                    -0.244 + 0.019 * (3. * PI * t).cos(),
                )
            });
        }
        m.block(WALNUT, v(0., -0.368, -0.411), v(0.102, 0.09, 0.35), 0.);
        m.block(WALNUT, v(0., -0.312, -0.451), v(0.728, 0.056, 0.51), 0.);
        if suite == 4 && !m.distant {
            m.grid(VELLUM, 12, 1, false, |u, t| {
                v(
                    0.374 * (u - 0.5),
                    -0.279 + 0.039 * (u * TAU).sin().abs(),
                    -0.506 + 0.212 * t,
                )
            });
            m.block(VELVET, v(0., -0.272, -0.394), v(0.015, 0.011, 0.254), 0.);
        }
        if !m.distant {
            let s = if suite == 4 { -1. } else { 1. };
            pillow(m, v(0.296 * s, -0.201, -0.787), s);
        }
    } else {
        let x = light;
        seat(
            m,
            v(-x.signum() * 0.512, -0.398, -0.724),
            x.signum() * HALF_PI,
            0.711,
            0.559,
            if suite == 5 { DAMASK } else { MOHAIR },
        );
        if !m.distant {
            m.block(WALNUT, v(0., 0.37, -1.054), v(1.329, 0.04, 0.286), 0.);
            m.block(BRASS, v(0., 0.383, -0.903), v(1.347, 0.023, 0.019), 0.);
        }
        if matches!(suite, 2 | 5) && !m.distant {
            landscape(m);
        }
        table(m, x, suite);
    }
}
