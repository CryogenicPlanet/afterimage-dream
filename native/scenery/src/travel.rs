//! Portable baggage, brass instruments and photographic apparatus.
use crate::model::*;
const SEAM: Finish = surface("linen", 0xe9ca96, 52, 6);
const CALF: Finish = surface("leather", 0x613123, 49, 5);
const HARD: Finish = surface("leather", 0x34201c, 44, 6);
const FELT: Finish = surface("velvet", 0x221720, 84, 0);
const BLACK: Finish = surface("enamel", 0x171820, 22, 42);
const LENS: Finish = surface("auto glass", 0x26426b, 6, 54);

fn handle(m: &mut Model, c: V) {
    for s in [-1., 1.] {
        let a = c + V::X * s * 0.084;
        m.block(GOLD, a, v(0.046, 0.009, 0.033), 0.004);
        m.apply(a + V::Y * 0.014, Quat::from_rotation_x(HALF_PI), |m| {
            m.ring(BRONZE, V::ZERO, 0.016, 0.004, 14)
        });
        m.arc(
            CALF,
            [
                a + V::Y * 0.027,
                a + V::Y * 0.066,
                c + v(s * 0.071, 0.063, 0.),
                c + v(s * 0.04, 0.063, 0.),
            ],
            0.009,
            0.014,
            6,
        );
        m.oval(
            GOLD,
            c + v(0.061 * s, 0.062, 0.),
            v(0.005, 0.014, 0.014),
            10,
        );
    }
    m.rod(
        CALF,
        c + v(-0.05, 0.063, 0.),
        c + v(0.05, 0.063, 0.),
        0.014,
        0.014,
        14,
    );
}

pub(crate) fn suitcase(m: &mut Model, seed: u32, f: Form) {
    let (w, h, d) = (f.width, f.height - 0.10, f.depth);
    let hh = h * 0.5 + 0.025;
    let color = [0x873f28, 0xb9753d, 0x6d2932, 0x284444, 0x372938, 0x394168][seed as usize % 6];
    let hide = surface("leather", color, 42, 5);
    let belt = if seed.is_multiple_of(2) { HARD } else { CALF };
    let decal_red = surface("paper", 0x9b2c26, 72, 0);
    let decal_blue = surface("paper", 0x244263, 72, 0);
    let decal_gold = surface("paper", 0xcfa452, 68, 4);
    m.solid(v(0., hh, 0.), v(w, h, d));
    m.block(hide, v(0., hh, 0.), v(w, h, d), 0.034);
    // Side seam and the deeper rear half of a hinged, leather travel trunk.
    m.block(
        HARD,
        v(0., hh, 0.032),
        v(w + 0.008, h + 0.008, 0.016),
        0.007,
    );
    m.block(
        GOLD,
        v(0., hh, 0.033),
        v(w + 0.010, h + 0.010, 0.005),
        0.002,
    );
    for side in [-1., 1.] {
        let z = side * d * 0.50;
        let dz = V::Z * side;
        // Raised stitched perimeter leather welt framing each broad valise face
        // plus horizontal brass-studded reinforcing trunk battens.
        let (pw, ph) = (w - 0.068, h - 0.068);
        for sy in [-1., 1.] {
            m.block(
                belt,
                v(0., hh + sy * ph * 0.5, z + 0.003 * side),
                v(pw + 0.022, 0.022, 0.008),
                0.004,
            );
            // Horizontal reinforcing leather batten with brass studs across the hide.
            let by = hh + sy * h * 0.255;
            m.block(
                belt,
                v(0., by, z + 0.004 * side),
                v(w - 0.09, 0.020, 0.009),
                0.003,
            );
            for sx in [-0.30, -0.10, 0.10, 0.30] {
                m.oval(
                    GOLD,
                    v(sx * w, by, z + 0.009 * side),
                    v(0.005, 0.005, 0.003),
                    6,
                );
            }
        }
        for sx in [-1., 1.] {
            m.block(
                belt,
                v(sx * pw * 0.5, hh, z + 0.003 * side),
                v(0.022, ph, 0.008),
                0.004,
            );
        }
        // Vintage hotel and alpine-rail travel stickers varied by suitcase seed.
        let flip = if side > 0. { 1. } else { -1. };
        let tilt_a = (0.24 - 0.15 * (seed % 3) as f32) * flip;
        let tilt_b = (-0.28 + 0.14 * (seed.wrapping_add(1) % 3) as f32) * flip;
        m.apply(
            v(
                -0.07 * flip,
                hh + 0.04 * (if seed.is_multiple_of(2) { 1. } else { -0.8 }),
                z + 0.0045 * side,
            ),
            Quat::from_rotation_z(tilt_a),
            |m| {
                let bg = if seed.is_multiple_of(2) {
                    decal_red
                } else {
                    decal_blue
                };
                m.block(IVORY, V::ZERO, v(0.118, 0.078, 0.002), 0.001);
                m.block(bg, dz * 0.0012, v(0.104, 0.064, 0.0015), 0.0005);
                m.block(
                    decal_gold,
                    v(0., 0.012, 0.0022 * side),
                    v(0.076, 0.012, 0.001),
                    0.,
                );
                m.block(
                    IVORY,
                    v(0., -0.012, 0.0022 * side),
                    v(0.064, 0.008, 0.001),
                    0.,
                );
            },
        );
        m.apply(
            v(
                0.085 * flip,
                hh - 0.035 * (if seed.is_multiple_of(3) { -1. } else { 1. }),
                z + 0.0045 * side,
            ),
            Quat::from_rotation_z(tilt_b),
            |m| {
                let bg = if seed.is_multiple_of(2) {
                    decal_blue
                } else {
                    decal_gold
                };
                m.apply(V::ZERO, Quat::from_rotation_x(HALF_PI), |m| {
                    m.disc(IVORY, V::ZERO, 0.044, 0.002, 18);
                    m.disc(bg, V::Y * (0.0012 * side), 0.036, 0.0015, 18);
                });
                m.block(IVORY, dz * 0.0024, v(0.052, 0.010, 0.001), 0.);
            },
        );
        for xsign in [-1., 1.] {
            let x = xsign * 0.218;
            m.block(belt, v(x, hh, 0.), v(0.046, h + 0.014, d + 0.014), 0.010);
            // Raised leather strap keeper loops flanking the buckle line.
            for dy in [-0.045, 0.145] {
                m.block(
                    HARD,
                    v(x, hh + dy, z + 0.009 * side),
                    v(0.054, 0.016, 0.008),
                    0.003,
                );
            }
            if !m.distant {
                for a in [-1., 1.] {
                    for j in 0..30 {
                        let pt = v(x + 0.018 * a, 0.049 + j as f32 * 0.012, z + 0.0075 * side);
                        m.rod(SEAM, pt, pt + V::Y * 0.006, 0.00065, 0.00065, 4);
                    }
                }
            }
            for ysign in [-1., 1.] {
                let off = v(
                    xsign * (w * 0.5 - 0.046),
                    hh + ysign * (h * 0.5 - 0.046),
                    z - 0.022 * side,
                );
                m.block(belt, off, v(0.104, 0.104, 0.062), 0.024);
                m.block(
                    BRONZE,
                    off + v(xsign * 0.009, ysign * 0.009, side * 0.004),
                    v(0.084, 0.084, 0.062),
                    0.022,
                );
                for p in [
                    v(-xsign * 0.018, 0.022 * ysign, 0.),
                    v(0.022 * xsign, -ysign * 0.018, 0.),
                    v(-xsign * 0.018, -ysign * 0.018, 0.),
                ] {
                    m.oval(GOLD, off + p + dz * 0.034, V::splat(0.0055), 6);
                }
            }
            if side < 0. {
                m.block(BRONZE, v(x, hh, z - 0.006), v(0.068, 0.098, 0.014), 0.006);
                m.rod(
                    GOLD,
                    v(x - 0.040, hh, z - 0.018),
                    v(x + 0.040, hh, z - 0.018),
                    0.011,
                    0.011,
                    10,
                );
            } else {
                let c = v(x, hh + 0.068, z + 0.009);
                for a in [-1., 1.] {
                    m.block(
                        GOLD,
                        c + v(0.028 * a, 0., 0.),
                        v(0.008, 0.066, 0.012),
                        0.003,
                    );
                    m.block(
                        GOLD,
                        c + v(0., 0.030 * a, 0.),
                        v(0.056, 0.008, 0.012),
                        0.003,
                    );
                }
                m.block(GOLD, c + v(0., 0., 0.006), v(0.006, 0.044, 0.010), 0.002);
                for j in 0..3 {
                    m.oval(
                        INK,
                        v(x, hh - j as f32 * 0.024, z + 0.0075),
                        v(0.0035, 0.0035, 0.002),
                        7,
                    );
                }
            }
            m.disc(
                GOLD,
                v(xsign * 0.27, 0.0125, side * 0.062),
                0.020,
                0.025,
                10,
            );
        }
    }
    handle(m, v(0., h + 0.027, 0.));
    for s in [-1., 1.] {
        let pos = v(s * 0.135, h + 0.028, 0.032);
        m.block(BRONZE, pos, v(0.052, 0.01, 0.064), 0.006);
        m.block(GOLD, pos + V::Y * 0.006, v(0.036, 0.008, 0.051), 0.004);
        m.oval(INK, pos + V::Y * 0.01, v(0.004, 0.003, 0.007), 7);
    }
    let tag = v(0.077, hh + 0.096, d * 0.5 + 0.022);
    for s in [-1., 1.] {
        m.arc(
            HARD,
            [
                v(0.084, h + 0.048, 0.),
                v(0.08 + s * 0.02, h + 0.05, 0.091),
                tag + v(0.029 * s, 0.11, 0.01),
                tag + V::Y * 0.05,
            ],
            0.002,
            0.002,
            9,
        );
    }
    m.apply(tag, Quat::from_rotation_z(f.variation * 0.8 - 0.4), |m| {
        m.block(CALF, V::ZERO, v(0.079, 0.134, 0.007), 0.005);
        m.block(IVORY, v(0., -0.007, 0.004), v(0.068, 0.102, 0.002), 0.002);
        m.apply(v(0., 0.054, 0.005), Quat::from_rotation_x(HALF_PI), |m| {
            m.ring(GOLD, V::ZERO, 0.005, 0.002, 9)
        });
        for (j, w) in [0.045, 0.034, 0.05, 0.029].iter().enumerate() {
            m.block(
                HARD,
                v(0., 0.007 - j as f32 * 0.013, 0.0053),
                v(*w, 0.0016, 0.001),
                0.,
            );
        }
    });
    // Travel stickers from past journeys: aged hotel & alpine rail labels.
    if !m.distant {
        let labels = [
            (
                v(-0.08, hh + 0.04, d * 0.5 + 0.003),
                0.18,
                v(0.095, 0.062, 0.002),
                surface("linen", 0xd8c398, 68, 2),
                surface("enamel", 0x9b2d26, 56, 4),
            ),
            (
                v(0.05, hh - 0.07, d * 0.5 + 0.003),
                -0.24,
                v(0.074, 0.074, 0.002),
                surface("linen", 0x26435c, 64, 3),
                surface("linen", 0xead7ac, 66, 2),
            ),
            (
                v(-0.03, hh + 0.02, -d * 0.5 - 0.003),
                0.12,
                v(0.102, 0.056, 0.002),
                surface("linen", 0xc89a4c, 66, 2),
                surface("linen", 0x2c2422, 70, 2),
            ),
        ];
        let count = 1 + (seed as usize % 3);
        for (pos, tilt, sz, bg, stripe) in labels.into_iter().take(count) {
            let z_sign = pos.z.signum();
            m.apply(pos, Quat::from_rotation_z(tilt), |m| {
                m.block(bg, V::ZERO, sz, 0.001);
                m.block(
                    stripe,
                    v(0., sz.y * 0.14, 0.0014 * z_sign),
                    v(sz.x * 0.78, sz.y * 0.24, 0.001),
                    0.,
                );
                m.block(
                    HARD,
                    v(0., -sz.y * 0.18, 0.0014 * z_sign),
                    v(sz.x * 0.62, sz.y * 0.08, 0.001),
                    0.,
                );
            });
        }
    }
}

fn lens(m: &mut Model, origin: V, r: f32) {
    m.apply(origin, Quat::from_rotation_x(HALF_PI), |m| {
        for (y, dy, scale, mat) in [
            (0., 0.023, 1., GOLD),
            (0.043, 0.077, 0.89, BLACK),
            (0.033, 0.021, 0.95, BRONZE),
            (0.055, 0.007, 0.92, GOLD),
            (0.082, 0.02, 0.99, BLACK),
            (0.093, 0.002, 0.83, INK),
            (0.095, 0.004, 0.66, LENS),
        ] {
            m.disc(mat, V::Y * y, r * scale, dy, 32);
        }
        m.ring(GOLD, V::Y * 0.093, r * 0.73, 0.0025, 36);
        m.oval(LENS, V::Y * 0.096, v(0.52, 0.10, 0.52) * r, 26);
        for j in 0..30 {
            m.rod(
                GOLD,
                radial(TAU * j as f32 / 30.) * r * 0.943 + V::Y * 0.024,
                radial(TAU * j as f32 / 30.) * r * 0.943 + V::Y * 0.042,
                0.0018,
                0.0018,
                5,
            );
        }
    });
}

pub(crate) fn camera(m: &mut Model, seed: u32, f: Form) {
    let wood = surface(
        "rosewood",
        if seed.is_multiple_of(3) {
            0x6a3e31
        } else {
            0x9e542b
        },
        36,
        6,
    );
    let height = f.height - 0.45;
    let o = V::Y * height;
    m.solid(V::Y * (height * 0.5), v(0.49, height, 0.49));
    m.solid(o + V::Y * 0.218, v(0.53, 0.43, 0.49));
    for j in 0..3 {
        let d = radial(PI + TAU * j as f32 / 3.);
        let a = o + d * 0.101 - V::Y * 0.035;
        let b = d * f.width * 0.48 + V::Y * 0.03;
        let dir = (a - b).normalize();
        let right = d.cross(V::Y);
        let ori = Quat::from_mat3(&glam::Mat3::from_cols(right, dir, right.cross(dir)));
        for s in [-1., 1.] {
            let p = right * 0.031 * s;
            m.rod(wood, a + p, b.lerp(a, 0.32) + p, 0.02, 0.015, 8);
            m.rod(
                BRONZE,
                a + p + V::Y * 0.014,
                a + p - V::Y * 0.084,
                0.021,
                0.017,
                8,
            );
        }
        m.apply(b, ori, |m| {
            m.block(wood, V::Y * 0.38, v(0.038, 0.76, 0.038), 0.005);
            for u in [0.012, 0.104, 0.483, 0.654, 0.731] {
                m.block(
                    if u < 0.14 { BLACK } else { BRONZE },
                    V::Y * u,
                    v(if u < 0.14 { 0.045 } else { 0.103 }, 0.044, 0.048),
                    0.004,
                );
            }
        });
        m.rod(INK, b - V::Y * 0.03, b + dir * 0.015, 0.02, 0.026, 9);
        m.rod(
            BRONZE,
            a.lerp(b, 0.42),
            V::Y * height * 0.52,
            0.006,
            0.006,
            7,
        );
    }
    m.rod(BLACK, V::Y * height * 0.50, o, 0.019, 0.017, 13);
    for (y, r, h, finish) in [
        (-0.048, 0.124, 0.07, BLACK),
        (-0.015, 0.133, 0.015, GOLD),
        (0., 0.119, 0.021, wood),
    ] {
        m.disc(finish, o + V::Y * y, r, h, 22);
    }
    m.block(wood, o + V::Y * 0.034, v(0.357, 0.044, 0.451), 0.01);
    // Brass corner protection plates and focusing rack rails along the bed.
    for s in [-1., 1.] {
        m.rod(
            GOLD,
            o + v(s * 0.158, 0.064, -0.21),
            o + v(s * 0.158, 0.064, 0.23),
            0.012,
            0.012,
            10,
        );
        m.block(
            BRONZE,
            o + v(s * 0.128, 0.058, 0.01),
            v(0.018, 0.008, 0.41),
            0.002,
        );
        m.apply(
            o + v(s * 0.19, 0.043, 0.16),
            Quat::from_rotation_z(HALF_PI),
            |m| {
                m.disc(BRONZE, V::ZERO, 0.036, 0.033, 20);
                m.ring(GOLD, V::Y * 0.013, 0.037, 0.003, 18);
                m.disc(GOLD, V::Y * 0.017, 0.016, 0.008, 12);
            },
        );
        // Rear tilt locking knob and tripod collar brass thumbscrew.
        m.apply(
            o + v(s * 0.228, 0.092, -0.176),
            Quat::from_rotation_z(HALF_PI),
            |m| m.disc(GOLD, V::ZERO, 0.021, 0.022, 14),
        );
    }
    let c = o + V::Y * 0.213;
    let ground_glass = surface("opal", 0x9aa49c, 34, 6).lit(2);
    let hood = surface("velvet", 0x2c1620, 88, 0);
    m.block(wood, c - V::Z * 0.178, v(0.429, 0.319, 0.077), 0.012);
    // Brass reinforcement corners on the rear mahogany box.
    for sx in [-1., 1.] {
        for sy in [-1., 1.] {
            m.block(
                GOLD,
                c + v(sx * 0.205, sy * 0.151, -0.178),
                v(0.034, 0.034, 0.084),
                0.005,
            );
            m.block(
                BRONZE,
                c + v(sx * 0.155, sy * 0.138, 0.163),
                v(0.028, 0.028, 0.056),
                0.004,
            );
        }
    }
    m.block(INK, c - V::Z * 0.218, v(0.383, 0.275, 0.018), 0.004);
    // Warm frosted ground-glass focusing screen with etched reticle, brass clips & folding hood flaps.
    m.block(ground_glass, c - V::Z * 0.228, v(0.326, 0.216, 0.008), 0.002);
    // Rule-of-thirds & center focusing reticle etched cleanly across the ground glass.
    for gx in [-0.055, 0.055] {
        m.block(INK, c + v(gx, 0., -0.233), v(0.0025, 0.208, 0.0015), 0.);
    }
    for gy in [-0.036, 0.036] {
        m.block(INK, c + v(0., gy, -0.233), v(0.318, 0.0025, 0.0015), 0.);
    }
    m.apply(c - V::Z * 0.233, Quat::from_rotation_x(HALF_PI), |m| {
        m.ring(INK, V::ZERO, 0.028, 0.0015, 16);
    });
    m.block(BRONZE, c + v(0., -0.145, -0.225), v(0.36, 0.016, 0.014), 0.003);
    m.block(GOLD, c + v(0., 0.145, -0.225), v(0.074, 0.020, 0.018), 0.003);
    // Spring-back brass tension straps & thumb latches framing the focusing back.
    for sx in [-1., 1.] {
        m.block(BRONZE, c + v(sx * 0.184, 0., -0.226), v(0.014, 0.244, 0.010), 0.002);
        for sy in [-1., 1.] {
            m.block(GOLD, c + v(sx * 0.156, sy * 0.102, -0.232), v(0.024, 0.012, 0.006), 0.002);
        }
    }
    // Hinged upper leather focusing hood flap propped slightly open to shield the screen.
    if !m.distant {
        m.apply(c + v(0., 0.128, -0.228), Quat::from_rotation_x(-0.55), |m| {
            m.block(BLACK, v(0., 0.006, -0.055), v(0.34, 0.009, 0.11), 0.003);
            m.block(GOLD, v(0., 0.011, -0.105), v(0.048, 0.004, 0.008), 0.001);
        });
    }
    // Protruding mahogany double dark-slide plate holder with brass pull ring.
    m.block(wood, c + v(0.04, 0.025, -0.194), v(0.39, 0.26, 0.022), 0.005);
    m.block(BLACK, c + v(0.245, 0.025, -0.194), v(0.052, 0.236, 0.012), 0.003);
    m.apply(
        c + v(0.276, 0.025, -0.194),
        Quat::from_rotation_y(HALF_PI),
        |m| m.ring(GOLD, V::ZERO, 0.016, 0.003, 12),
    );
    // Focusing dark-cloth folded neatly over the top-left corner and hanging off the left flank,
    // leaving the rear ground-glass screen & mahogany joinery cleanly exposed.
    if !m.distant {
        m.grid(hood, 10, 12, false, |u, t| {
            let z = mix(-0.02, -0.195, u);
            let pleat = 0.009 * (u * TAU * 2.5 + t * 1.1).sin() * t;
            let (x, y) = if t < 0.30 {
                let s = t / 0.30;
                (mix(-0.07, -0.222, s), 0.166 + 0.008 * (s * PI).sin())
            } else {
                let s = (t - 0.30) / 0.70;
                (-0.222 - 0.032 * s + pleat, mix(0.164, -0.24, s))
            };
            c + v(x, y, z + pleat * 0.4)
        });
        // Maker's brass plaque on the side of the rear standard.
        m.block(GOLD, c + v(0.217, 0.02, -0.175), v(0.005, 0.044, 0.072), 0.001);
        m.block(INK, c + v(0.219, 0.02, -0.175), v(0.003, 0.034, 0.06), 0.);
        // Braided shutter-release cable looping from the lens down beside the tripod head.
        m.arc(
            BLACK,
            [
                c + v(0.088, -0.045, 0.245),
                c + v(0.21, -0.18, 0.18),
                c + v(0.23, -0.44, -0.04),
                c + v(0.13, -0.56, -0.14),
            ],
            0.0045,
            0.0045,
            14,
        );
        m.rod(
            GOLD,
            c + v(0.13, -0.56, -0.14),
            c + v(0.115, -0.625, -0.15),
            0.009,
            0.007,
            8,
        );
        m.oval(BRONZE, c + v(0.112, -0.634, -0.152), v(0.014, 0.01, 0.014), 8);
    }
    for j in 0..15 {
        let t = j as f32 / 14.;
        let ridge = if j % 2 == 0 { 0.014 } else { 0. };
        m.block(
            if j % 2 == 0 { FELT } else { INK },
            c + V::Z * (t * 0.273 - 0.13),
            v(0.369 - 0.102 * t + ridge, 0.257 - 0.054 * t + ridge, 0.024),
            0.004,
        );
    }
    m.block(wood, c + V::Z * 0.163, v(0.33, 0.293, 0.051), 0.009);
    m.block(BRONZE, c + V::Z * 0.193, v(0.271, 0.246, 0.012), 0.005);
    m.block(wood, c + V::Z * 0.2, v(0.26, 0.231, 0.006), 0.003);
    lens(m, c + V::Z * 0.203, 0.087);
    for s in [-1., 1.] {
        m.rod(
            BRONZE,
            c + v(0.147 * s, -0.153, 0.19),
            c + v(0.147 * s, 0.116, 0.19),
            0.008,
            0.008,
            9,
        );
        for j in [-1., 1.] {
            m.oval(GOLD, c + v(0.119 * s, 0.1 * j, 0.204), V::splat(0.006), 9);
        }
    }
    let flash = c + v(-0.247, 0.271, -0.136);
    m.block(
        BRONZE,
        c + v(-0.22, 0.05, -0.156),
        v(0.081, 0.044, 0.064),
        0.009,
    );
    m.rod(BLACK, flash - V::Y * 0.24, flash, 0.016, 0.016, 10);
    m.ring(GOLD, flash - V::Y * 0.12, 0.021, 0.004, 14);
    m.apply(flash, Quat::from_rotation_x(HALF_PI), |m| {
        m.turn(
            STEEL,
            V::ZERO,
            36,
            &[
                (0., -0.067),
                (0.031, -0.031),
                (0.077, -0.02),
                (0.111, 0.014),
                (0.128, 0.049),
                (0.124, 0.052),
                (0.108, 0.021),
                (0.052, -0.021),
                (0., -0.026),
            ],
        );
        m.ring(BRONZE, V::Y * 0.049, 0.128, 0.004, 32);
        // Brass socket, clear glass flashbulb and internal warm filament glow.
        m.disc(GOLD, V::Y * -0.012, 0.022, 0.024, 14);
        m.oval(GLASS, V::Y * 0.024, v(0.032, 0.044, 0.032), 14);
        m.oval(
            surface("opal", 0xffe4b0, 22, 5).lit(7),
            V::Y * 0.022,
            v(0.012, 0.024, 0.012),
            10,
        );
    });
    handle(m, c + v(0., 0.16, -0.175));
}

/// Bidirectional stage microphone. The yoke, suspension housing and grille
/// are separate pieces so they still read in a tight close-up.
pub(crate) fn microphone(m: &mut Model, seed: u32, f: Form) {
    let trim = if seed.is_multiple_of(2) { GOLD } else { STEEL };
    let neck = f.height - 0.148;
    m.solid(v(0., neck * 0.5, 0.), v(0.245, neck, 0.245));
    m.turn(
        BLACK,
        V::ZERO,
        36,
        &[
            (0.001, 0.),
            (0.161, 0.),
            (0.177, 0.015),
            (0.176, 0.026),
            (0.144, 0.052),
            (0.046, 0.057),
            (0.03, 0.124),
            (0., 0.125),
        ],
    );
    m.ring(trim, V::Y * 0.031, 0.164, 0.004, 40);
    m.rod(BLACK, V::Y * 0.05, V::Y * 0.89, 0.018, 0.018, 18);
    m.rod(trim, V::Y * 0.89, V::Y * (neck - 0.109), 0.011, 0.011, 14);
    for y in [0.145, 0.89, neck - 0.127] {
        m.disc(trim, V::Y * y, 0.024, 0.034, 20);
        m.disc(BLACK, V::Y * (y + 0.014), 0.025, 0.008, 20);
    }
    for s in [-1., 1.] {
        let swivel = v(0.085 * s, neck - 0.018, 0.);
        m.arc(
            trim,
            [
                V::Y * (neck - 0.128),
                v(0.085 * s, neck - 0.128, 0.),
                v(0.085 * s, neck - 0.091, 0.),
                swivel,
            ],
            0.012,
            0.011,
            12,
        );
        m.rod(
            trim,
            swivel - V::X * 0.03,
            swivel + V::X * 0.018,
            0.015,
            0.015,
            22,
        );
    }
    let mesh = surface("woven mesh", 0x171821, 64, 14);
    m.apply(
        V::Y * neck,
        Quat::from_rotation_x(-0.21 + 0.23 * f.variation),
        |m| {
            m.block(mesh, V::ZERO, v(0.131, 0.221, 0.112), 0.046);
            for i in -5_i32..=5 {
                let y = i as f32 * 0.0176;
                let edge = (i.abs() - 3).max(0) as f32;
                m.block(
                    trim,
                    v(0., y, 0.),
                    v(
                        0.144 - 0.005 * edge * edge,
                        0.007,
                        0.121 - 0.004 * edge * edge,
                    ),
                    0.0034,
                );
            }
            m.block(trim, V::ZERO, v(0.012, 0.208, 0.126), 0.005);
            for s in [-1., 1.] {
                m.block(trim, v(0., 0.101 * s, 0.), v(0.103, 0.023, 0.084), 0.011);
                m.block(trim, v(s * 0.064, 0., 0.), v(0.017, 0.154, 0.012), 0.006);
            }
            m.block(BLACK, v(0., -0.064, 0.062), v(0.043, 0.028, 0.007), 0.003);
            m.block(trim, v(0., -0.064, 0.067), v(0.036, 0.014, 0.004), 0.001);
        },
    );
    m.arc(
        BLACK,
        [
            v(0., neck - 0.093, -0.03),
            v(-0.021, neck - 0.19, -0.17),
            v(0.08, 1.11, -0.04),
            v(0., 0.89, -0.021),
        ],
        0.005,
        0.005,
        12,
    );
    for i in 0..3 {
        let y = i as f32 * 0.25 + 0.11;
        m.tube(BLACK, 9, 18, |t| {
            (v(0., y + 0.25 * t, 0.) - radial(t * TAU) * 0.021, 0.005)
        });
    }
}

/// A mechanical camera at hand scale. The optical axis is +Z. The tripod
/// camera at the platform is a different, much larger instrument.
pub(crate) fn rangefinder(m: &mut Model, seed: u32, f: Form) {
    let metal = if seed.is_multiple_of(4) {
        BRONZE
    } else {
        surface("steel", 0xcec4b2, 27, 84)
    };
    let body = surface(
        "leather",
        if seed.is_multiple_of(5) {
            0x4b2820
        } else {
            0x18161b
        },
        66,
        6,
    );
    let barrel = surface("enamel", 0x222329, 23, 71);
    let ink = surface("auto glass", 0x060918, 10, 31);
    let glass = surface("auto glass", 0x1a5673, 9, 54);
    let frame = surface("steel", 0x9f9084, 19, 92);
    let mid = V::Y * 0.047;
    m.solid(mid, v(f.width, 0.094, 0.069));
    m.block(body, mid, v(f.width, 0.082, 0.068), 0.009);
    m.block(metal, V::Y * 0.006, v(f.width - 0.003, 0.012, 0.066), 0.005);
    m.block(metal, V::Y * 0.084, v(f.width, 0.023, 0.069), 0.005);
    m.block(barrel, v(-0.016, 0.086, 0.), v(0.059, 0.018, 0.071), 0.002);
    for (x, w) in [(-0.03, 0.019), (0.002, 0.015), (0.052, 0.014)] {
        let p = v(x, 0.085, 0.0358);
        m.block(BLACK, p, v(w + 0.004, 0.016, 0.004), 0.001);
        m.block(glass, p + V::Z * 0.002, v(w, 0.011, 0.004), 0.001);
    }
    for (x, width, h) in [
        (-0.049, 0.014, 0.011),
        (0.054, 0.016, 0.012),
        (-0.017, 0.007, 0.006),
    ] {
        let c = v(x, 0.095, 0.);
        m.disc(barrel, c + V::Y * h * 0.4, width, h, 24);
        m.disc(metal, c + V::Y * h, width * 0.96, 0.003, 24);
        m.disc(BLACK, c + V::Y * (h + 0.0015), width * 0.52, 0.001, 20);
        if !m.distant {
            for idx in 0..24 {
                let d = radial(TAU * idx as f32 / 24.);
                let a = c + d * width;
                m.rod(frame, a, a + V::Y * h * 0.83, 0.0005, 0.0006, 5);
            }
        }
    }
    for s in [-1., 1.] {
        let p = mid + v(s * 0.077, 0.017, 0.);
        m.apply(p, Quat::from_rotation_x(HALF_PI), |m| {
            m.ring(metal, V::ZERO, 0.006, 0.0016, 14)
        });
        for h in [0.0065, 0.083] {
            let p = v(0.065 * s, h, 0.0335);
            m.rod(BLACK, p, p + V::Z * 0.0017, 0.002, 0.002, 10);
        }
    }
    m.apply(mid + V::Z * 0.027, Quat::from_rotation_x(HALF_PI), |m| {
        m.turn(
            barrel,
            V::ZERO,
            44,
            &[
                (0.003, 0.),
                (0.043, 0.),
                (0.043, 0.018),
                (0.039, 0.021),
                (0.04, 0.039),
                (0.039, 0.048),
                (0.043, 0.05),
                (0.044, 0.064),
                (0.043, 0.069),
                (0.031, 0.069),
                (0.028, 0.065),
                (0.026, 0.058),
                (0.003, 0.058),
            ],
        );
        for (y, r, d, paint) in [
            (0.012, 0.043, 0.002, metal),
            (0.019, 0.041, 0.0012, GOLD),
            (0.043, 0.04, 0.002, frame),
            (0.051, 0.043, 0.001, metal),
            (0.067, 0.043, 0.001, metal),
            (0.069, 0.032, 0.0009, frame),
            (0.065, 0.0275, 0.001, glass),
            (0.065, 0.024, 0.0007, ink),
        ] {
            m.ring(paint, V::Y * y, r, d, 32);
        }
        m.oval(ink, V::Y * 0.058, v(0.028, 0.008, 0.028), 30);
        m.disc(glass, V::Y * 0.065, 0.014, 0.001, 24);
        m.disc(ink, V::Y * 0.066, 0.011, 0.001, 24);
        m.oval(STEEL, v(0.007, 0.0667, 0.01), v(0.0035, 0.0008, 0.002), 10);
        if !m.distant {
            for idx in 0..72 {
                let q = radial(TAU * idx as f32 / 72.);
                m.rod(
                    BLACK,
                    q * 0.04 + V::Y * 0.024,
                    q * 0.04 + V::Y * 0.039,
                    0.0013,
                    0.0013,
                    5,
                );
                if idx % 2 == 0 {
                    let p = q * 0.038 + V::Y * 0.0692;
                    m.rod(
                        if idx == 0 { GOLD } else { IVORY },
                        p,
                        p - q * (if idx % 6 == 0 { 0.004 } else { 0.002 }),
                        0.0005,
                        0.0005,
                        5,
                    );
                }
            }
        }
    });
}
