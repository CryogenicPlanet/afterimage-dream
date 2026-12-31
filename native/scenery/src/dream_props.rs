//! Lived-in dressing for the railway platform and the archive glasshouse.
//! Each room compiles into one instanced asset in room coordinates, keeping
//! draw calls constant while heavy obstacles register real collision boxes.
use crate::model::*;

const IRON: Finish = surface("wrought", 0x262930, 48, 62);
const IRON_WORN: Finish = surface("wrought", 0x3b3838, 58, 52);
const BRASS: Finish = surface("gilt", 0xd8a356, 26, 84);
const BRONZE_AGED: Finish = surface("aged bronze", 0x6f4a32, 46, 62);
const OAK: Finish = surface("oak", 0x73482d, 52, 2);
const WALNUT: Finish = surface("walnut", 0x4b2d21, 44, 4);
const TRUNK_RED: Finish = surface("leather", 0x6e2729, 48, 4);
const TRUNK_TAN: Finish = surface("leather", 0x9c6234, 46, 4);
const TRUNK_DARK: Finish = surface("leather", 0x312624, 52, 5);
const TRUNK_NAVY: Finish = surface("leather", 0x213044, 48, 5);
const CANVAS_OLIVE: Finish = surface("linen", 0x45513a, 82, 0);
const FELT_DARK: Finish = surface("velvet", 0x201d26, 84, 0);
const RIBBON_RED: Finish = surface("silk", 0x86212c, 48, 3);
const WOOL_SCARF: Finish = surface("velvet", 0x4c242c, 88, 0);
const PAPER: Finish = surface("paper", 0xe5d8bc, 76, 0);
const PAPER_AGED: Finish = surface("paper", 0xcfb688, 80, 0);
const RED_WAX: Finish = surface("wax", 0x8c1c1e, 34, 0);
const INK_PRINT: Finish = surface("shadow", 0x221d1a, 78, 0);
const RUBBER: Finish = surface("tyre", 0x1b1a1f, 80, 0);
const TIN: Finish = surface("steel", 0xb8bab5, 34, 82);
const ENAMEL_CREAM: Finish = surface("enamel", 0xe3dac6, 28, 4);
const ENAMEL_NAVY: Finish = surface("enamel", 0x152538, 30, 14);
const ENAMEL_GREEN: Finish = surface("enamel", 0x19533f, 24, 16);
const ENAMEL_RED: Finish = surface("enamel", 0x8d2721, 34, 8);
const BATH: Finish = surface("auto glass", 0x1a3036, 7, 36).alpha(78);
const AMBER: Finish = surface("auto glass", 0x5c280c, 10, 26).alpha(86);
const COBALT_BOTTLE: Finish = surface("auto glass", 0x162b58, 10, 28).alpha(88);
const CLEAR_JUG: Finish = surface("auto glass", 0x6b7f86, 8, 36).alpha(54);
const GLASS_COVER: Finish = surface("auto glass", 0x8fb0c2, 8, 36).alpha(22);
const WARM_BULB: Finish = surface("opal", 0xffd58e, 24, 4).lit(20);
const SHADE_WARM: Finish = surface("linen", 0xf2c986, 62, 0).alpha(86).lit(4);
const WATER_LIGHT: Finish = surface("opal", 0xdceeff, 20, 4).lit(16);
const DIAL_ENAMEL: Finish = surface("enamel", 0xe5d5b2, 36, 4).lit(1);
const TERRACOTTA: Finish = surface("stone", 0x9b543a, 72, 0);
const COPPER: Finish = surface("aged bronze", 0xb66238, 28, 82);
const PRINT: Finish = surface("silverprint", 0xb49778, 51, 3);
const LEAF_GOLD: Finish = surface("linen", 0xa86428, 66, 0);
const LEAF_RUST: Finish = surface("linen", 0x7a3420, 70, 0);
const LEAF_OLIVE: Finish = surface("linen", 0x4c5832, 68, 0);
const FILM_DARK: Finish = surface("auto glass", 0x181c22, 16, 28).alpha(86);

/// Build one of our platform or archive set-dressing assets by name.
pub(crate) fn dress(m: &mut Model, kind: &str, seed: u32) -> bool {
    match kind {
        "platform_clock" => platform_clock(m),
        "platform_set" => platform_set(m, seed),
        "archive_set" => archive_set(m, seed),
        _ => return false,
    }
    true
}

fn yaw(a: f32) -> Quat {
    Quat::from_rotation_y(a)
}

fn solid(m: &mut Model, c: V, s: V) {
    let [x, y, z] = [V::X, V::Y, V::Z].map(|a| (m.angle * a).abs());
    m.solid(m.origin + m.angle * c, x * s.x + y * s.y + z * s.z);
}

/// Thick double-faced cast-iron & brass railway station clock with recessed
/// aged enamel dials, standoff spade hands, scroll hangers and convex cover glass.
fn platform_clock(m: &mut Model) {
    let r = 0.56;
    let center = V::Y * r;
    let half_d = 0.148;
    // Deep double-faced drum housing with stepped brass bezels & rivet band.
    m.apply(center, Quat::from_rotation_x(HALF_PI), |m| {
        m.turn(
            IRON,
            V::ZERO,
            56,
            &[
                (r - 0.06, -half_d - 0.015),
                (r - 0.025, -half_d - 0.012),
                (r, -half_d + 0.022),
                (r + 0.016, -half_d + 0.045),
                (r + 0.016, half_d - 0.045),
                (r, half_d - 0.022),
                (r - 0.025, half_d + 0.012),
                (r - 0.06, half_d + 0.015),
            ],
        );
        // Central bronze band and brass rivets around the drum wall.
        m.ring(BRONZE_AGED, V::ZERO, r + 0.016, 0.014, 56);
        for s in [-1., 1.] {
            m.ring(BRASS, V::Y * (s * (half_d + 0.008)), r - 0.026, 0.017, 56);
            m.ring(
                BRONZE_AGED,
                V::Y * (s * (half_d - 0.015)),
                r - 0.044,
                0.008,
                48,
            );
            // Recessed dial plate set well inside the bezel so depth reads from oblique angles.
            m.disc(
                DIAL_ENAMEL,
                V::Y * (s * (half_d - 0.036)),
                r - 0.052,
                0.008,
                56,
            );
            // Subtle inner chapter rings.
            m.ring(
                BRONZE_AGED,
                V::Y * (s * (half_d - 0.030)),
                r - 0.088,
                0.0025,
                52,
            );
            m.ring(
                BRONZE_AGED,
                V::Y * (s * (half_d - 0.030)),
                r - 0.225,
                0.003,
                44,
            );
            // Convex glass cover dome catching dusk sky & warm lamp reflections.
            m.grid(GLASS_COVER, 32, 6, true, |u, t| {
                let rad = (r - 0.036) * (1. - t);
                let dome = 0.036 * (1. - (1. - t) * (1. - t));
                radial(TAU * u) * rad + V::Y * (s * (half_d + 0.005 + dome))
            });
        }
        if !m.distant {
            for j in 0..24 {
                let d = radial(TAU * j as f32 / 24.);
                m.oval(BRASS, d * (r + 0.022), V::splat(0.007), 6);
            }
        }
    });
    // Both clock faces get crisp hour/minute ticks, Roman numerals and standoff spade hands.
    for face in [-1., 1.] {
        let rot = if face > 0. { Quat::IDENTITY } else { yaw(PI) };
        m.apply(center, rot, |m| {
            let z_dial = half_d - 0.030;
            for j in 0..60 {
                let angle = TAU * j as f32 / 60.;
                let major = j % 5 == 0;
                let thick = if major { 0.017 } else { 0.005 };
                let height = if major { 0.056 } else { 0.024 };
                m.apply(V::ZERO, Quat::from_rotation_z(-angle), |m| {
                    m.block(
                        INK_PRINT,
                        v(0., r - 0.125, z_dial),
                        v(thick, height, 0.005),
                        0.001,
                    );
                    if !major {
                        return;
                    }
                    let chars = [
                        "XII", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI",
                    ][j / 5];
                    let y = r - 0.184;
                    let mut x = -chars
                        .chars()
                        .map(|ch| if ch == 'I' { 0.018 } else { 0.038 })
                        .sum::<f32>()
                        * 0.5;
                    for ch in chars.chars() {
                        let width = if ch == 'I' { 0.018 } else { 0.038 };
                        for dir in [-1., 1.] {
                            let u = x + width * 0.5;
                            let a = if ch == 'I' { u } else { u + dir * 0.014 };
                            let b = if ch == 'X' { u - dir * 0.014 } else { u };
                            m.rod(
                                INK_PRINT,
                                v(a, y + 0.026, z_dial),
                                v(b, y - 0.026, z_dial),
                                0.004,
                                0.004,
                                5,
                            );
                            if ch == 'I' {
                                break;
                            }
                        }
                        x += width;
                    }
                });
            }
            // Spade hour and minute hands raised above the dial face so they cast subtle depth.
            for (angle, len, z, width) in [
                (0.783, 0.295, z_dial + 0.014, 0.022),
                (-0.92, 0.382, z_dial + 0.024, 0.013),
            ] {
                m.apply(V::ZERO, Quat::from_rotation_z(angle), |m| {
                    m.block(
                        INK_PRINT,
                        v(0., len * 0.5 - 0.045, z),
                        v(width, len + 0.09, 0.008),
                        0.002,
                    );
                    m.oval(
                        INK_PRINT,
                        v(0., len * 0.72, z),
                        v(width * 1.25, 0.042, 0.006),
                        8,
                    );
                });
            }
            m.oval(BRASS, V::Z * (z_dial + 0.031), V::splat(0.022), 10);
        });
    }
    // Ornate wrought-iron scroll brackets and finial collar meeting the hanger rod.
    let top = 1.52;
    m.rod(
        BRONZE_AGED,
        center + V::Y * (r - 0.01),
        V::Y * (top - 0.05),
        0.042,
        0.046,
        14,
    );
    m.disc(BRASS, V::Y * (top - 0.045), 0.098, 0.054, 22);
    m.disc(IRON, V::Y * (top - 0.01), 0.16, 0.022, 22);
    m.oval(
        BRASS,
        center - V::Y * (r + 0.055),
        v(0.038, 0.064, 0.038),
        10,
    );
    for s in [-1., 1.] {
        m.arc(
            IRON,
            [
                center + v(s * 0.42, r - 0.14, 0.),
                center + v(s * 0.34, r + 0.22, 0.),
                center + v(s * 0.12, r + 0.14, 0.),
                v(s * 0.04, top - 0.09, 0.),
            ],
            0.016,
            0.014,
            12,
        );
        m.oval(
            BRASS,
            center + v(s * 0.38, r - 0.08, 0.),
            V::splat(0.024),
            8,
        );
        // Twin brass gooseneck dial cowl lamps illuminating both clock faces from a visible source.
        m.arc(
            BRASS,
            [
                v(0., top - 0.14, s * 0.03),
                v(0., top - 0.05, s * 0.16),
                v(0., top - 0.08, s * 0.27),
                v(0., top - 0.16, s * 0.28),
            ],
            0.008,
            0.007,
            8,
        );
        m.rod(
            BRONZE_AGED,
            v(-0.085, top - 0.17, s * 0.28),
            v(0.085, top - 0.17, s * 0.28),
            0.024,
            0.024,
            10,
        );
        m.rod(
            WARM_BULB,
            v(-0.068, top - 0.19, s * 0.265),
            v(0.068, top - 0.19, s * 0.265),
            0.011,
            0.011,
            8,
        );
    }
}

fn spoked_wheel(m: &mut Model, c: V, r: f32) {
    m.apply(c, Quat::from_rotation_z(HALF_PI), |m| {
        m.ring(RUBBER, V::ZERO, r, 0.018, 22);
        m.ring(IRON, V::ZERO, r - 0.014, 0.012, 20);
        m.disc(BRONZE_AGED, V::ZERO, 0.032, 0.042, 12);
        for j in 0..8 {
            let d = radial(TAU * j as f32 / 8.);
            m.rod(IRON_WORN, d * 0.026, d * (r - 0.016), 0.008, 0.007, 6);
        }
    });
}

fn trunk(m: &mut Model, c: V, size: V, hide: Finish, straps: Finish, turn: f32) {
    m.apply(c, yaw(turn), |m| {
        let (w, h, d) = (size.x, size.y, size.z);
        m.block(hide, V::Y * (h * 0.5), size, 0.024);
        // Hinged brass seam and leather retaining straps.
        m.block(
            BRONZE_AGED,
            V::Y * (h * 0.68),
            v(w + 0.008, 0.014, d + 0.008),
            0.004,
        );
        for s in [-1., 1.] {
            m.block(
                straps,
                v(s * w * 0.28, h * 0.5, 0.),
                v(0.038, h + 0.012, d + 0.012),
                0.007,
            );
            m.block(
                BRASS,
                v(s * w * 0.28, h * 0.68, d * 0.5 + 0.008),
                v(0.048, 0.056, 0.012),
                0.003,
            );
            // Corner brass protectors.
            for sx in [-1., 1.] {
                for sy in [-1., 1.] {
                    m.block(
                        BRONZE_AGED,
                        v(
                            sx * (w * 0.5 - 0.022),
                            h * 0.5 + sy * (h * 0.5 - 0.022),
                            s * (d * 0.5 - 0.022),
                        ),
                        v(0.052, 0.052, 0.052),
                        0.012,
                    );
                }
            }
        }
        // Top leather grab handle and hanging destination tag.
        m.arc(
            straps,
            [
                v(-0.08, h, 0.),
                v(-0.07, h + 0.055, 0.),
                v(0.07, h + 0.055, 0.),
                v(0.08, h, 0.),
            ],
            0.01,
            0.01,
            8,
        );
        m.apply(
            v(0.06, h - 0.04, d * 0.5 + 0.01),
            Quat::from_rotation_z(-0.22),
            |m| {
                m.block(PAPER_AGED, V::ZERO, v(0.055, 0.09, 0.003), 0.001);
                m.block(ENAMEL_RED, v(0., 0.015, 0.002), v(0.042, 0.014, 0.001), 0.);
            },
        );
    });
}

fn luggage_trolley(m: &mut Model, c: V, turn: f32, seed: u32) {
    m.apply(c, yaw(turn), |m| {
        solid(m, v(0., 0.58, 0.), v(0.84, 1.16, 1.48));
        let deck_y = 0.28;
        // Cast-iron frame rails and oak slatted bed.
        for s in [-1., 1.] {
            m.block(
                IRON,
                v(s * 0.36, deck_y - 0.02, 0.),
                v(0.052, 0.064, 1.38),
                0.008,
            );
            spoked_wheel(m, v(s * 0.41, 0.19, 0.34), 0.19);
            spoked_wheel(m, v(s * 0.38, 0.135, -0.44), 0.135);
        }
        m.rod(
            IRON_WORN,
            v(-0.42, 0.19, 0.34),
            v(0.42, 0.19, 0.34),
            0.018,
            0.018,
            8,
        );
        m.rod(
            IRON_WORN,
            v(-0.39, 0.135, -0.44),
            v(0.39, 0.135, -0.44),
            0.016,
            0.016,
            8,
        );
        for i in 0..7 {
            let x = -0.30 + i as f32 * 0.10;
            m.block(OAK, v(x, deck_y + 0.018, 0.), v(0.082, 0.026, 1.34), 0.005);
        }
        // Curved brass-capped push rail & luggage retaining bars at rear end.
        for s in [-1., 1.] {
            m.rod(
                IRON,
                v(s * 0.36, deck_y, -0.66),
                v(s * 0.36, 1.06, -0.70),
                0.02,
                0.018,
                8,
            );
            m.rod(
                IRON,
                v(s * 0.36, deck_y, -0.42),
                v(s * 0.36, 0.84, -0.68),
                0.013,
                0.013,
                6,
            );
            m.rod(
                IRON,
                v(s * 0.36, deck_y, 0.64),
                v(s * 0.36, 0.56, 0.68),
                0.016,
                0.016,
                6,
            );
        }
        for y in [0.56, 0.80] {
            m.rod(
                IRON_WORN,
                v(-0.36, y, -0.68),
                v(0.36, y, -0.68),
                0.012,
                0.012,
                6,
            );
        }
        m.rod(
            BRASS,
            v(-0.37, 1.06, -0.70),
            v(0.37, 1.06, -0.70),
            0.022,
            0.022,
            10,
        );
        m.rod(
            IRON,
            v(-0.36, 0.56, 0.68),
            v(0.36, 0.56, 0.68),
            0.014,
            0.014,
            6,
        );
        // Distinct luggage arrangements per trolley so adjacent porters' carts never clone.
        let top = deck_y + 0.031;
        if seed.is_multiple_of(2) {
            trunk(
                m,
                v(-0.02, top, -0.14),
                v(0.66, 0.34, 0.44),
                TRUNK_RED,
                TRUNK_DARK,
                0.05,
            );
            trunk(
                m,
                v(0.03, top + 0.34, -0.16),
                v(0.56, 0.25, 0.36),
                TRUNK_TAN,
                TRUNK_DARK,
                -0.09,
            );
            // Stitched leather hatbox with brass clasp, oval travel crest & crimson satin ribbon.
            let hb = v(-0.04, top, 0.34);
            m.disc(PAPER, hb + V::Y * 0.14, 0.20, 0.28, 22);
            m.disc(TRUNK_RED, hb + V::Y * 0.265, 0.212, 0.048, 22);
            m.ring(BRASS, hb + V::Y * 0.242, 0.206, 0.004, 22);
            m.ring(RIBBON_RED, hb + V::Y * 0.14, 0.202, 0.014, 22);
            m.block(TRUNK_DARK, hb + V::Y * 0.145, v(0.032, 0.30, 0.43), 0.005);
            m.block(
                BRASS,
                hb + v(0.202, 0.23, 0.),
                v(0.012, 0.042, 0.034),
                0.002,
            );
            m.oval(
                ENAMEL_NAVY,
                hb + v(0.201, 0.12, 0.04),
                v(0.006, 0.046, 0.068),
                10,
            );
            // Rag-paper parcel with twine wrap, red wax seal & folded wool travel rug.
            m.apply(v(0.06, top + 0.59, -0.14), yaw(0.18), |m| {
                m.block(PAPER_AGED, V::Y * 0.075, v(0.30, 0.15, 0.22), 0.012);
                m.block(BRONZE_AGED, V::Y * 0.075, v(0.306, 0.156, 0.010), 0.002);
                m.block(BRONZE_AGED, V::Y * 0.075, v(0.010, 0.156, 0.226), 0.002);
                m.disc(RED_WAX, V::Y * 0.154, 0.020, 0.006, 10);
            });
            m.apply(v(0.14, top + 0.06, 0.40), yaw(-0.25), |m| {
                m.block(WOOL_SCARF, V::ZERO, v(0.28, 0.09, 0.24), 0.032);
            });
        } else {
            // Second trolley: long navy steamer trunk, slatted wine crate & canvas duffel bag.
            trunk(
                m,
                v(-0.01, top, -0.02),
                v(0.62, 0.30, 0.82),
                TRUNK_NAVY,
                TRUNK_TAN,
                -0.04,
            );
            // Slatted wooden champagne crate resting atop the front half of the trunk.
            m.apply(v(0.02, top + 0.30, 0.20), yaw(0.14), |m| {
                m.block(OAK, v(0., 0.014, 0.), v(0.42, 0.020, 0.32), 0.004);
                for sx in [-1., 1.] {
                    for sz in [-1., 1.] {
                        m.block(
                            WALNUT,
                            v(sx * 0.195, 0.12, sz * 0.145),
                            v(0.026, 0.24, 0.026),
                            0.004,
                        );
                    }
                }
                for sy in [0.07, 0.18] {
                    for sz in [-1., 1.] {
                        m.block(OAK, v(0., sy, sz * 0.152), v(0.42, 0.052, 0.014), 0.003);
                    }
                    for sx in [-1., 1.] {
                        m.block(OAK, v(sx * 0.202, sy, 0.), v(0.014, 0.052, 0.30), 0.003);
                    }
                }
                for (dx, dz) in [
                    (-0.11, -0.06),
                    (0.0, -0.05),
                    (0.11, -0.06),
                    (-0.06, 0.06),
                    (0.07, 0.06),
                ] {
                    m.disc(AMBER, v(dx, 0.15, dz), 0.036, 0.24, 10);
                    m.disc(BRASS, v(dx, 0.285, dz), 0.015, 0.034, 8);
                }
            });
            // Cylindrical olive canvas duffel bag with leather end caps & straps.
            m.apply(v(-0.04, top + 0.42, -0.22), yaw(-0.24), |m| {
                m.rod(
                    CANVAS_OLIVE,
                    v(-0.24, 0., 0.),
                    v(0.24, 0., 0.),
                    0.118,
                    0.115,
                    14,
                );
                m.rod(
                    TRUNK_DARK,
                    v(-0.26, 0., 0.),
                    v(-0.23, 0., 0.),
                    0.121,
                    0.121,
                    14,
                );
                m.rod(
                    TRUNK_DARK,
                    v(0.23, 0., 0.),
                    v(0.26, 0., 0.),
                    0.121,
                    0.121,
                    14,
                );
                for sx in [-0.11, 0.11] {
                    m.rod(
                        TRUNK_TAN,
                        v(sx - 0.016, 0., 0.),
                        v(sx + 0.016, 0., 0.),
                        0.124,
                        0.124,
                        14,
                    );
                }
            });
            // Rolled leather folio & umbrella tucked along the front rail.
            m.apply(v(0.02, top + 0.07, 0.50), yaw(0.08), |m| {
                m.rod(
                    TRUNK_RED,
                    v(-0.28, 0., 0.),
                    v(0.28, 0., 0.),
                    0.062,
                    0.062,
                    12,
                );
                m.rod(BRASS, v(-0.14, 0., 0.), v(-0.12, 0., 0.), 0.065, 0.065, 10);
                m.rod(BRASS, v(0.12, 0., 0.), v(0.14, 0., 0.), 0.065, 0.065, 10);
            });
        }
    });
}

fn fedora_hat(m: &mut Model, c: V, turn: f32) {
    m.apply(c, yaw(turn), |m| {
        // Gently curved felt brim + creased crown + crimson grosgrain ribbon band.
        m.grid(FELT_DARK, 24, 5, true, |u, t| {
            let a = TAU * u;
            let r = mix(0.092, 0.172, t);
            let dip = 0.014 * a.cos() * t - 0.016 * (a * 2.).cos() * t * t;
            v(a.sin() * r * 0.88, 0.018 + dip, a.cos() * r * 1.06)
        });
        m.grid(FELT_DARK, 24, 7, true, |u, t| {
            let a = TAU * u;
            let r = 0.094 * (1. - 0.18 * t * t);
            let pinch = 0.016 * (a.cos().max(0.)).powi(2) * (t * PI).sin();
            let crease = if t > 0.85 {
                -0.018 * (1. - a.sin().abs())
            } else {
                0.
            };
            v(
                a.sin() * (r - pinch) * 0.86,
                0.018 + 0.118 * t + crease,
                a.cos() * r * 1.05,
            )
        });
        m.disc(FELT_DARK, V::Y * 0.124, 0.072, 0.008, 18);
        m.turn(RIBBON_RED, V::Y * 0.022, 22, &[(0.096, 0.), (0.096, 0.028)]);
    });
}

fn newspaper(m: &mut Model, c: V, turn: f32) {
    m.apply(c, yaw(turn), |m| {
        m.grid(PAPER, 6, 5, false, |u, t| {
            let arch = 0.009 * (u * PI).sin();
            v((u - 0.5) * 0.30, 0.006 + arch, (0.5 - t) * 0.22)
        });
        for i in 0..4 {
            let z = -0.07 + i as f32 * 0.044;
            m.block(INK_PRINT, v(-0.06, 0.016, z), v(0.11, 0.001, 0.014), 0.);
            m.block(INK_PRINT, v(0.065, 0.016, z), v(0.10, 0.001, 0.010), 0.);
        }
    });
}

fn timetable_kiosk(m: &mut Model, c: V, turn: f32) {
    m.apply(c, yaw(turn), |m| {
        solid(m, v(0., 1.15, 0.), v(1.56, 2.30, 0.30));
        // Twin cast-iron posts with plinths and ornate finials.
        for s in [-1., 1.] {
            let x = s * 0.72;
            m.block(IRON, v(x, 0.12, 0.), v(0.16, 0.24, 0.22), 0.015);
            m.rod(IRON, v(x, 0.12, 0.), v(x, 2.18, 0.), 0.036, 0.032, 12);
            m.ring(BRASS, v(x, 0.26, 0.), 0.046, 0.01, 14);
            m.ring(BRASS, v(x, 2.08, 0.), 0.044, 0.01, 14);
            m.oval(BRASS, v(x, 2.24, 0.), v(0.044, 0.062, 0.044), 10);
        }
        // Timber & brass display cabinet framing the procedural timetable plane.
        m.block(WALNUT, v(0., 1.48, -0.025), v(1.42, 1.12, 0.11), 0.014);
        m.block(BRASS, v(0., 1.48, 0.034), v(1.34, 1.04, 0.016), 0.004);
        m.block(IRON, v(0., 0.88, 0.), v(1.44, 0.08, 0.14), 0.01);
        m.block(IRON, v(0., 2.09, 0.), v(1.52, 0.09, 0.16), 0.012);
        // Hooded brass picture lamp projecting over the timetable face.
        for s in [-1., 1.] {
            m.arc(
                BRASS,
                [
                    v(s * 0.36, 2.08, 0.02),
                    v(s * 0.36, 2.16, 0.14),
                    v(s * 0.36, 2.14, 0.28),
                    v(s * 0.36, 2.05, 0.32),
                ],
                0.009,
                0.008,
                8,
            );
        }
        m.rod(
            ENAMEL_GREEN,
            v(-0.46, 2.05, 0.32),
            v(0.46, 2.05, 0.32),
            0.036,
            0.036,
            12,
        );
        m.rod(
            WARM_BULB,
            v(-0.40, 2.02, 0.30),
            v(0.40, 2.02, 0.30),
            0.018,
            0.018,
            8,
        );
    });
}

fn litter_bin(m: &mut Model, c: V) {
    solid(m, c + V::Y * 0.42, v(0.46, 0.84, 0.46));
    m.turn(
        IRON,
        c,
        16,
        &[
            (0., 0.),
            (0.21, 0.),
            (0.22, 0.04),
            (0.18, 0.09),
            (0.17, 0.72),
            (0.21, 0.78),
            (0.20, 0.81),
            (0.16, 0.79),
            (0.15, 0.12),
            (0., 0.12),
        ],
    );
    m.ring(BRASS, c + V::Y * 0.78, 0.212, 0.011, 18);
    m.ring(BRONZE_AGED, c + V::Y * 0.12, 0.185, 0.009, 16);
}

fn oil_lantern(m: &mut Model, c: V) {
    m.turn(
        BRONZE_AGED,
        c,
        14,
        &[
            (0., 0.),
            (0.088, 0.),
            (0.092, 0.024),
            (0.082, 0.078),
            (0.056, 0.094),
            (0., 0.094),
        ],
    );
    m.disc(GLASS_COVER, c + V::Y * 0.18, 0.056, 0.16, 14);
    m.oval(WARM_BULB, c + V::Y * 0.16, v(0.024, 0.042, 0.024), 10);
    m.turn(
        BRONZE_AGED,
        c + V::Y * 0.26,
        14,
        &[(0.074, 0.), (0.068, 0.024), (0.042, 0.062), (0., 0.075)],
    );
    for j in 0..4 {
        let d = radial(TAU * j as f32 / 4.);
        m.rod(
            BRASS,
            c + d * 0.072 + V::Y * 0.08,
            c + d * 0.068 + V::Y * 0.26,
            0.005,
            0.005,
            5,
        );
    }
    m.arc(
        BRASS,
        [
            c + v(-0.072, 0.27, 0.),
            c + v(-0.09, 0.40, 0.),
            c + v(0.09, 0.40, 0.),
            c + v(0.072, 0.27, 0.),
        ],
        0.005,
        0.005,
        10,
    );
}

fn fallen_leaf(m: &mut Model, c: V, turn: f32, scale: f32, mat: Finish) {
    m.apply(c, yaw(turn), |m| {
        m.grid(mat, 3, 2, false, |u, t| {
            let x = (u - 0.5) * 0.105 * scale;
            let width = (u * PI).sin() * 0.042 * scale;
            let z = (0.5 - t) * 2. * width;
            let curl = 0.011 * scale * ((2. * u - 1.).powi(2) + (2. * t - 1.).powi(2) * 0.7);
            v(x, 0.004 + curl, z)
        });
    });
}

fn leaf_scatter(m: &mut Model, center: V, count: usize, min_r: f32, max_r: f32, seed: u32) {
    let mut rng = Random::new(seed);
    let mats = [LEAF_GOLD, LEAF_RUST, LEAF_OLIVE];
    let n = if m.distant { count / 3 } else { count };
    for i in 0..n {
        let a = rng.span(0., TAU);
        let r = mix(min_r, max_r, rng.unit().sqrt());
        let p = center + radial(a) * r;
        fallen_leaf(
            m,
            p,
            rng.span(0., TAU),
            rng.span(0.75, 1.45),
            mats[i % mats.len()],
        );
    }
}

/// Vintage brass & dark-iron photographer's tripod modeling lamp with an open
/// hammered-brass parabolic reflector dish aimed toward the portrait sitter/camera.
fn studio_stand_lamp(m: &mut Model, c: V, turn: f32) {
    m.apply(c, yaw(turn), |m| {
        solid(m, V::Y * 0.90, v(0.46, 1.80, 0.46));
        // Three folding splayed tripod legs meeting a central brass locking collar.
        for j in 0..3 {
            let d = radial(TAU * j as f32 / 3. + 0.35);
            let foot = d * 0.30 + V::Y * 0.012;
            let knee = d * 0.055 + V::Y * 0.46;
            m.rod(WALNUT, foot, knee, 0.013, 0.015, 8);
            m.disc(RUBBER, d * 0.30 + V::Y * 0.008, 0.017, 0.016, 10);
            m.rod(IRON, d * 0.16 + V::Y * 0.25, V::Y * 0.27, 0.007, 0.007, 6);
        }
        m.disc(BRONZE_AGED, V::Y * 0.46, 0.044, 0.052, 14);
        m.disc(IRON, V::Y * 0.27, 0.032, 0.026, 12);
        // Telescoping chrome-and-brass mast with knurled height collar.
        m.rod(IRON, V::Y * 0.26, V::Y * 1.18, 0.016, 0.015, 12);
        m.disc(BRASS, V::Y * 1.18, 0.024, 0.034, 14);
        m.rod(BRASS, V::Y * 1.18, V::Y * 1.72, 0.011, 0.010, 10);
        // Articulated brass yoke supporting the tilted parabolic reflector dish.
        m.arc(
            BRONZE_AGED,
            [
                v(-0.15, 1.81, 0.),
                v(-0.14, 1.67, 0.),
                v(0.14, 1.67, 0.),
                v(0.15, 1.81, 0.),
            ],
            0.009,
            0.009,
            10,
        );
        m.apply(v(0., 1.82, 0.), Quat::from_rotation_x(0.18), |m| {
            // Back ventilated brass housing + flared conical reflector dish opening toward +Z.
            m.apply(V::ZERO, Quat::from_rotation_x(HALF_PI), |m| {
                m.turn(
                    BRONZE_AGED,
                    V::ZERO,
                    22,
                    &[
                        (0., -0.14),
                        (0.052, -0.135),
                        (0.058, -0.06),
                        (0.088, 0.01),
                        (0.168, 0.13),
                        (0.160, 0.132),
                        (0.076, 0.01),
                        (0., -0.05),
                    ],
                );
                m.ring(BRASS, V::Y * 0.13, 0.165, 0.006, 22);
                m.ring(BRASS, V::Y * -0.08, 0.059, 0.005, 16);
            });
            // Glowing opal modeling bulb inside the open reflector mouth.
            m.oval(WARM_BULB, v(0., 0., 0.055), v(0.044, 0.044, 0.056), 12);
        });
        if !m.distant {
            // Coiled dark cloth power cable resting neatly beside the tripod foot.
            m.arc(
                RUBBER,
                [
                    v(0., 1.70, -0.06),
                    v(-0.07, 1.15, -0.04),
                    v(0.06, 0.55, 0.05),
                    v(-0.12, 0.02, 0.14),
                ],
                0.005,
                0.005,
                12,
            );
            m.ring(RUBBER, v(-0.12, 0.012, 0.14), 0.072, 0.006, 14);
        }
    });
}

/// Slender Victorian cast-iron & brass railway platform standard lantern with a
/// clear bevelled glass cage so warm light falls directly across nearby faces.
fn platform_lamp_post(m: &mut Model, c: V) {
    solid(m, c + V::Y * 1.26, v(0.36, 2.52, 0.36));
    // Fluted cast-iron base plinth and tapering station column.
    m.turn(
        IRON,
        c,
        18,
        &[
            (0., 0.),
            (0.165, 0.),
            (0.172, 0.036),
            (0.145, 0.09),
            (0.112, 0.16),
            (0.092, 0.44),
            (0.056, 0.54),
            (0.042, 1.98),
            (0.068, 2.04),
            (0.048, 2.08),
            (0., 2.08),
        ],
    );
    for (y, r) in [(0.16, 0.118), (0.52, 0.064), (1.98, 0.052), (2.06, 0.072)] {
        m.ring(BRASS, c + V::Y * y, r, 0.009, 18);
    }
    // Classic Victorian ladder rest crossbar beneath the lantern frog.
    m.rod(
        IRON_WORN,
        c + v(-0.24, 1.92, 0.),
        c + v(0.24, 1.92, 0.),
        0.011,
        0.011,
        8,
    );
    for s in [-1., 1.] {
        m.oval(BRASS, c + v(s * 0.25, 1.92, 0.), V::splat(0.018), 8);
    }
    // Four slender curved bronze frog arms holding the glass lantern cage.
    for j in 0..4 {
        let d = radial(TAU * j as f32 / 4. + HALF_PI * 0.5);
        m.rod(
            BRONZE_AGED,
            c + d * 0.046 + V::Y * 2.05,
            c + d * 0.125 + V::Y * 2.16,
            0.008,
            0.007,
            6,
        );
        m.rod(
            BRASS,
            c + d * 0.125 + V::Y * 2.16,
            c + d * 0.156 + V::Y * 2.40,
            0.007,
            0.007,
            6,
        );
    }
    m.ring(BRONZE_AGED, c + V::Y * 2.16, 0.126, 0.009, 16);
    m.ring(BRONZE_AGED, c + V::Y * 2.40, 0.158, 0.010, 16);
    // Clear glass lantern walls (alpha < 1 so raytraced light escapes cleanly).
    m.turn(
        GLASS_COVER,
        c + V::Y * 2.16,
        12,
        &[(0.122, 0.), (0.152, 0.24)],
    );
    // Glowing warm filament globe inside the glass cage.
    m.oval(WARM_BULB, c + V::Y * 2.28, v(0.046, 0.062, 0.046), 12);
    // Stepped cast-iron pagoda cap and brass finial spire.
    m.turn(
        IRON,
        c + V::Y * 2.40,
        16,
        &[
            (0.172, 0.),
            (0.162, 0.025),
            (0.095, 0.095),
            (0.045, 0.125),
            (0.056, 0.142),
            (0.022, 0.175),
            (0., 0.21),
        ],
    );
    m.oval(BRASS, c + V::Y * 2.62, v(0.018, 0.028, 0.018), 8);
}

/// Tall Art Deco bronze & brass standing conservatory floor lamp with a glowing
/// translucent pleated cream-amber parchment shade.
fn conservatory_floor_lamp(m: &mut Model, c: V) {
    solid(m, c + V::Y * 0.90, v(0.38, 1.80, 0.38));
    // Weighted stepped bronze & brass plinth base.
    m.turn(
        BRONZE_AGED,
        c,
        20,
        &[
            (0., 0.),
            (0.182, 0.),
            (0.186, 0.024),
            (0.152, 0.054),
            (0.092, 0.088),
            (0.036, 0.135),
            (0.020, 0.175),
            (0., 0.175),
        ],
    );
    m.ring(BRASS, c + V::Y * 0.054, 0.154, 0.007, 20);
    // Slender reeded brass stem with turned decorative knops.
    m.rod(
        BRONZE_AGED,
        c + V::Y * 0.16,
        c + V::Y * 1.54,
        0.015,
        0.013,
        12,
    );
    for (y, r) in [(0.34, 0.026), (0.94, 0.024), (1.46, 0.028)] {
        m.oval(BRASS, c + V::Y * y, v(r, r * 1.15, r), 12);
    }
    // Delicate brass harp struts supporting the translucent parchment shade.
    for j in 0..3 {
        let d = radial(TAU * j as f32 / 3.);
        m.rod(
            BRASS,
            c + V::Y * 1.48,
            c + d * 0.14 + V::Y * 1.73,
            0.005,
            0.005,
            6,
        );
    }
    // Glowing translucent pleated cream-amber shade (alpha < 1 -> unobstructed raytraced light).
    m.turn(
        SHADE_WARM,
        c + V::Y * 1.48,
        24,
        &[
            (0.228, 0.),
            (0.192, 0.13),
            (0.142, 0.26),
            (0.136, 0.26),
            (0.186, 0.13),
            (0.222, 0.),
        ],
    );
    m.ring(BRASS, c + V::Y * 1.48, 0.228, 0.005, 24);
    m.ring(BRASS, c + V::Y * 1.74, 0.142, 0.005, 24);
    // Warm opal bulb visible inside the open shade + turned brass finial above.
    m.oval(WARM_BULB, c + V::Y * 1.58, v(0.036, 0.048, 0.036), 12);
    m.rod(BRASS, c + V::Y * 1.73, c + V::Y * 1.79, 0.008, 0.006, 8);
    m.oval(BRASS, c + V::Y * 1.81, v(0.018, 0.026, 0.018), 8);
    if !m.distant {
        m.ring(RUBBER, c + v(0.14, 0.008, -0.10), 0.068, 0.005, 14);
    }
}

fn platform_set(m: &mut Model, seed: u32) {
    // Two loaded porter's luggage trolleys parked clear of walking routes.
    luggage_trolley(m, v(-5.85, 0., 2.85), 0.18, seed);
    luggage_trolley(m, v(-5.68, 0., -6.82), -0.14, seed + 1);
    // Motivated photographer's studio modeling lamp beside Ada & the camera, and a
    // Victorian platform lamp standard in front-right of the waiting woman by the bench.
    studio_stand_lamp(m, v(-0.42, 0., 4.65), -2.16);
    platform_lamp_post(m, v(-4.15, 0., -1.45));
    // Departure timetable kiosk along the west concourse wall between tree & bench.
    timetable_kiosk(m, v(-6.34, 0., -0.82), HALF_PI);
    // Forgotten hat, newspaper & folded scarf on the benches.
    fedora_hat(m, v(-6.12, 0.448, -1.78), 0.42);
    newspaper(m, v(-6.10, 0.448, -2.55), -0.26);
    // Rolled umbrella leaning against the far north bench.
    m.rod(
        FELT_DARK,
        v(-5.86, 0.02, -8.12),
        v(-5.98, 0.72, -8.28),
        0.017,
        0.011,
        8,
    );
    m.arc(
        WALNUT,
        [
            v(-5.98, 0.72, -8.28),
            v(-6.02, 0.81, -8.31),
            v(-5.95, 0.84, -8.36),
            v(-5.92, 0.78, -8.34),
        ],
        0.011,
        0.010,
        7,
    );
    // Folded wool scarf & ticket folder on the south bench.
    m.apply(v(-6.12, 0.468, 7.65), yaw(0.31), |m| {
        m.block(WOOL_SCARF, V::ZERO, v(0.24, 0.036, 0.34), 0.016);
    });
    // Cast-iron station litter bins tucked beside the piers.
    litter_bin(m, v(-6.36, 0., -3.52));
    litter_bin(m, v(-6.36, 0., 3.72));
    // Vintage railway oil lantern glowing beside Mira's suitcases.
    oil_lantern(m, v(0.36, 0., -4.68));
    // Recessed cast-iron drainage grating running parallel to the platform coping.
    let grate_x = 1.44;
    for s in [-1., 1.] {
        m.block(
            IRON,
            v(grate_x + s * 0.088, 0.004, 0.),
            v(0.018, 0.008, 25.4),
            0.002,
        );
    }
    if !m.distant {
        for i in -62..=62 {
            let z = i as f32 * 0.20;
            m.block(
                IRON_WORN,
                v(grate_x, 0.003, z),
                v(0.16, 0.006, 0.038),
                0.001,
            );
        }
        // Fallen leaves & dropped tickets around the two platform trees and benches.
        leaf_scatter(m, v(-5.99, 0., -4.71), 16, 0.62, 1.55, seed + 11);
        leaf_scatter(m, v(-6.11, 0., 0.48), 16, 0.62, 1.50, seed + 23);
        for (x, z, a) in [
            (-5.45, -1.95, 0.4),
            (-4.92, 4.15, -0.7),
            (0.92, -4.35, 1.1),
            (-1.25, 2.45, -0.3),
        ] {
            m.apply(v(x, 0.003, z), yaw(a), |m| {
                m.block(PAPER_AGED, V::ZERO, v(0.082, 0.002, 0.042), 0.);
                m.block(
                    ENAMEL_RED,
                    v(-0.025, 0.0012, 0.),
                    v(0.012, 0.001, 0.036),
                    0.,
                );
            });
        }
        // Hanging iron brackets for the overhead enamel platform signs along the west piers
        // and the suspended concourse sign facing down the platform.
        for z in [-6.0, -2.0, 2.0] {
            m.rod(
                IRON,
                v(-6.88, 3.68, z - 0.68),
                v(-6.88, 4.02, z - 0.68),
                0.011,
                0.011,
                6,
            );
            m.rod(
                IRON,
                v(-6.88, 3.68, z + 0.68),
                v(-6.88, 4.02, z + 0.68),
                0.011,
                0.011,
                6,
            );
        }
        for sx in [-0.56, 0.56] {
            m.rod(
                IRON,
                v(-4.25 + sx, 3.74, -2.0),
                v(-4.25 + sx, 5.18, -2.0),
                0.013,
                0.013,
                6,
            );
            m.disc(BRASS, v(-4.25 + sx, 3.76, -2.0), 0.022, 0.016, 10);
        }
    }
}

fn drying_line(m: &mut Model, a: V, b: V, count: usize, seed: u32) {
    let mut rng = Random::new(seed);
    let dir = (b - a).normalize();
    let line_yaw = (-dir.z).atan2(dir.x);
    let sag = 0.08;
    // Slightly sagging taut hemp/brass wire strung between piers.
    m.tube(BRONZE_AGED, 5, 14, |t| {
        let p = a.lerp(b, t) - V::Y * (sag * 4. * t * (1. - t));
        (p, 0.0035)
    });
    for i in 0..count {
        let u = (i as f32 + 0.5) / count as f32;
        let p = a.lerp(b, u) - V::Y * (sag * 4. * u * (1. - u));
        let skew = rng.span(-0.09, 0.09);
        let twist = rng.span(-0.18, 0.18);
        let curl = rng.span(0.018, 0.036);
        let w = 0.25;
        let h = 0.19;
        m.apply(
            p,
            yaw(line_yaw + twist) * Quat::from_rotation_z(skew),
            |m| {
                // Wooden spring clothespin gripping the wire.
                m.block(OAK, v(0., 0.004, 0.006), v(0.015, 0.062, 0.014), 0.003);
                m.block(OAK, v(0., 0.004, -0.006), v(0.015, 0.062, 0.009), 0.002);
                m.rod(
                    TIN,
                    v(-0.011, 0.005, 0.008),
                    v(0.011, 0.005, 0.008),
                    0.0035,
                    0.0035,
                    5,
                );
                // Hanging damp photographic print with outward +Z normal and upright UVs.
                let pt = |s: f32, v_t: f32, off: f32| {
                    let x = (s - 0.5) * w;
                    let drop = 1. - v_t;
                    let y = -0.018 - drop * h;
                    let bow = curl * (drop * drop + 0.3 * (2. * s - 1.).powi(2));
                    v(x, y, bow + off)
                };
                m.grid(PAPER, 4, 4, false, |s, t| pt(s, t, 0.));
                m.grid(PAPER, 4, 4, false, |s, t| pt(1. - s, t, -0.002));
                m.grid(PRINT, 4, 4, false, |s, t| {
                    pt(0.06 + 0.88 * s, 0.06 + 0.88 * t, 0.0018)
                });
            },
        );
    }
}

fn can_stack(m: &mut Model, c: V, levels: usize, r: f32, seed: u32) {
    let mut rng = Random::new(seed);
    let labels = [ENAMEL_RED, PAPER, PAPER_AGED, ENAMEL_NAVY];
    let mut y = 0.;
    for i in 0..levels {
        let h = 0.024 + 0.006 * (i % 2) as f32;
        let rad = r * (1. - 0.04 * i as f32);
        let dx = if i == 0 { 0. } else { rng.span(-0.009, 0.009) };
        let dz = if i == 0 { 0. } else { rng.span(-0.009, 0.009) };
        let p = c + v(dx, y + h * 0.5, dz);
        m.disc(TIN, p, rad, h, 18);
        m.disc(
            labels[(seed as usize + i) % labels.len()],
            p,
            rad + 0.0007,
            h * 0.52,
            16,
        );
        m.disc(TIN, p + V::Y * (h * 0.45), rad * 1.03, 0.008, 18);
        y += h;
    }
}

fn terracotta_pot(m: &mut Model, c: V, scale: f32) {
    m.turn(
        TERRACOTTA,
        c,
        14,
        &[
            (0., 0.),
            (0.08 * scale, 0.),
            (0.118 * scale, 0.17 * scale),
            (0.128 * scale, 0.176 * scale),
            (0.128 * scale, 0.215 * scale),
            (0.105 * scale, 0.215 * scale),
            (0.095 * scale, 0.16 * scale),
            (0., 0.16 * scale),
        ],
    );
}

fn watering_can(m: &mut Model, c: V, turn: f32) {
    m.apply(c, yaw(turn), |m| {
        m.turn(
            COPPER,
            V::ZERO,
            16,
            &[
                (0., 0.),
                (0.11, 0.),
                (0.114, 0.014),
                (0.098, 0.24),
                (0.085, 0.248),
                (0., 0.248),
            ],
        );
        m.ring(BRASS, V::Y * 0.24, 0.098, 0.006, 16);
        m.rod(
            COPPER,
            v(0.09, 0.04, 0.),
            v(0.34, 0.25, 0.),
            0.022,
            0.009,
            8,
        );
        m.disc(BRASS, v(0.355, 0.262, 0.), 0.028, 0.018, 12);
        m.arc(
            COPPER,
            [
                v(-0.08, 0.22, 0.),
                v(-0.22, 0.26, 0.),
                v(-0.21, 0.06, 0.),
                v(-0.09, 0.05, 0.),
            ],
            0.009,
            0.009,
            10,
        );
    });
}

fn wash_bench(m: &mut Model, c: V, turn: f32) {
    m.apply(c, yaw(turn), |m| {
        let (w, h, d) = (1.38, 0.84, 0.54);
        solid(m, V::Y * (h * 0.5), v(w, h, d));
        // Timber darkroom wash trestle with lower bottle shelf.
        for sx in [-1., 1.] {
            for sz in [-1., 1.] {
                m.block(
                    WALNUT,
                    v(sx * 0.62, h * 0.5, sz * 0.21),
                    v(0.06, h, 0.06),
                    0.008,
                );
            }
        }
        m.block(OAK, V::Y * (h - 0.022), v(w, 0.044, d), 0.009);
        m.block(OAK, V::Y * 0.24, v(w - 0.08, 0.032, d - 0.08), 0.006);
        // Three hollow ceramic wash trays filled with glossy dark water.
        for (i, x) in [-0.42, 0.0, 0.42].into_iter().enumerate() {
            let tc = v(x, h + 0.002, 0.02);
            let (tw, td, th) = (0.34, 0.40, 0.052);
            m.block(
                ENAMEL_CREAM,
                tc + V::Y * 0.007,
                v(tw - 0.01, 0.012, td - 0.01),
                0.003,
            );
            for s in [-1., 1.] {
                m.block(
                    ENAMEL_CREAM,
                    tc + v(s * (tw * 0.5 - 0.007), th * 0.5, 0.),
                    v(0.014, th, td),
                    0.004,
                );
                m.block(
                    ENAMEL_CREAM,
                    tc + v(0., th * 0.5, s * (td * 0.5 - 0.007)),
                    v(tw, th, 0.014),
                    0.004,
                );
                m.rod(
                    ENAMEL_NAVY,
                    tc + v(s * tw * 0.5, th, -td * 0.5),
                    tc + v(s * tw * 0.5, th, td * 0.5),
                    0.007,
                    0.007,
                    6,
                );
                m.rod(
                    ENAMEL_NAVY,
                    tc + v(-tw * 0.5, th, s * td * 0.5),
                    tc + v(tw * 0.5, th, s * td * 0.5),
                    0.007,
                    0.007,
                    6,
                );
            }
            if i == 0 {
                // Submerged print & wooden developing tongs resting across the first wash tray.
                m.apply(
                    tc + v(-0.01, 0.018, 0.02),
                    Quat::from_rotation_x(-HALF_PI) * Quat::from_rotation_z(0.14),
                    |m| {
                        m.block(PAPER, V::ZERO, v(0.21, 0.15, 0.003), 0.001);
                        m.grid(PRINT, 1, 1, false, |u, t| {
                            v((u - 0.5) * 0.19, (t - 0.5) * 0.13, 0.002)
                        });
                    },
                );
                m.rod(
                    OAK,
                    tc + v(-0.11, th + 0.006, 0.06),
                    tc + v(0.11, 0.036, -0.04),
                    0.006,
                    0.005,
                    6,
                );
                m.rod(
                    OAK,
                    tc + v(-0.11, th + 0.006, 0.06),
                    tc + v(0.11, 0.048, -0.02),
                    0.006,
                    0.005,
                    6,
                );
                m.oval(
                    ENAMEL_RED,
                    tc + v(0.112, 0.042, -0.03),
                    v(0.012, 0.010, 0.018),
                    8,
                );
            } else if i == 1 {
                m.apply(
                    tc + v(0., 0.018, 0.),
                    Quat::from_rotation_x(-HALF_PI),
                    |m| {
                        m.block(PAPER, V::ZERO, v(0.22, 0.16, 0.003), 0.001);
                        m.grid(PRINT, 1, 1, false, |u, t| {
                            v((u - 0.5) * 0.20, (t - 0.5) * 0.14, 0.002)
                        });
                    },
                );
                // Glass darkroom thermometer resting against the rear wall of the middle tray.
                m.rod(
                    GLASS_COVER,
                    tc + v(-0.10, 0.024, -0.15),
                    tc + v(0.12, th + 0.012, -0.17),
                    0.006,
                    0.006,
                    6,
                );
                m.oval(ENAMEL_RED, tc + v(-0.10, 0.024, -0.15), V::splat(0.009), 8);
            } else {
                // Coiled black rubber wash siphon hose arching over the rim of the rinse tray.
                m.arc(
                    RUBBER,
                    [
                        tc + v(0.08, 0.028, 0.04),
                        tc + v(0.12, th + 0.042, -0.14),
                        tc + v(0.02, th + 0.025, -0.24),
                        tc + v(-0.08, -0.18, -0.26),
                    ],
                    0.010,
                    0.010,
                    12,
                );
            }
            m.block(
                BATH,
                tc + V::Y * (th * 0.66),
                v(tw - 0.032, 0.004, td - 0.032),
                0.001,
            );
        }
        // Clamped brass gooseneck darkroom work lamp mounted to the rear edge of the wash trestle.
        m.apply(v(0.06, h, -0.22), Quat::IDENTITY, |m| {
            m.block(BRONZE_AGED, v(0., 0.016, 0.), v(0.075, 0.042, 0.065), 0.006);
            m.arc(
                BRASS,
                [
                    v(0., 0.032, 0.),
                    v(0., 0.44, -0.06),
                    v(0., 0.66, 0.08),
                    v(0., 0.60, 0.24),
                ],
                0.010,
                0.008,
                12,
            );
            m.apply(v(0., 0.58, 0.24), Quat::from_rotation_x(0.18), |m| {
                m.turn(
                    ENAMEL_GREEN,
                    V::ZERO,
                    18,
                    &[
                        (0., 0.062),
                        (0.032, 0.052),
                        (0.11, 0.004),
                        (0.125, -0.038),
                        (0.116, -0.040),
                        (0., 0.036),
                    ],
                );
                m.ring(BRASS, V::Y * -0.038, 0.124, 0.004, 18);
                m.oval(WARM_BULB, V::Y * -0.008, v(0.030, 0.038, 0.030), 10);
            });
        });
        // Varied lower shelf darkroom vessels: clear demijohn jug, amber bottle, cobalt fixer & funnel.
        m.turn(
            CLEAR_JUG,
            v(-0.44, 0.256, 0.02),
            14,
            &[
                (0., 0.),
                (0.092, 0.),
                (0.112, 0.09),
                (0.105, 0.18),
                (0.042, 0.25),
                (0.030, 0.29),
                (0.036, 0.305),
            ],
        );
        m.disc(OAK, v(-0.44, 0.568, 0.02), 0.024, 0.032, 10);
        m.disc(AMBER, v(-0.18, 0.256 + 0.145, -0.04), 0.064, 0.29, 14);
        m.disc(PAPER_AGED, v(-0.18, 0.256 + 0.14, -0.04), 0.065, 0.11, 12);
        m.disc(IRON, v(-0.18, 0.256 + 0.305, -0.04), 0.022, 0.038, 10);
        m.disc(COBALT_BOTTLE, v(0.01, 0.256 + 0.115, 0.05), 0.054, 0.23, 14);
        m.disc(PAPER, v(0.01, 0.256 + 0.11, 0.05), 0.055, 0.085, 12);
        m.disc(IRON, v(0.01, 0.256 + 0.245, 0.05), 0.020, 0.034, 10);
        // Brass chemical pouring funnel resting beside the canisters.
        m.apply(v(0.18, 0.292, -0.03), Quat::from_rotation_z(0.65), |m| {
            m.turn(
                BRASS,
                V::ZERO,
                14,
                &[
                    (0.011, -0.06),
                    (0.014, 0.),
                    (0.062, 0.082),
                    (0.058, 0.084),
                    (0.011, 0.004),
                ],
            );
        });
        can_stack(m, v(0.39, 0.256, 0.04), 4, 0.075, 41);
        // Hanging linen darkroom towel over a brass rail at one end.
        m.rod(
            BRASS,
            v(0.71, h - 0.06, -0.18),
            v(0.71, h - 0.06, 0.18),
            0.009,
            0.009,
            6,
        );
        m.grid(PAPER, 6, 8, false, |u, t| {
            let z = (u - 0.5) * 0.30;
            let pleat = 0.012 * (u * TAU * 3.).sin() * t;
            v(0.72 + pleat, h - 0.06 - t * 0.40, z)
        });
    });
}

fn archive_set(m: &mut Model, seed: u32) {
    // Overhead & bay-spanning print drying lines hung with curling wet prints.
    drying_line(m, v(4.52, 2.26, -1.75), v(4.52, 2.26, 2.85), 9, seed + 3);
    drying_line(m, v(3.52, 2.18, -6.58), v(4.62, 2.18, -4.65), 6, seed + 17);
    drying_line(m, v(-4.42, 2.26, 2.95), v(-4.42, 2.26, -1.35), 8, seed + 29);
    // Darkroom wash trestle beside the west wall near the sink mark.
    wash_bench(m, v(-4.26, 0., -6.35), HALF_PI);
    // Tall brass conservatory floor lamp beside the archive cabinet lighting the man
    // at the water curtain and casting warm sidelight into the falling mist.
    conservatory_floor_lamp(m, v(1.06, 0., -5.82));
    // Brass banker's lamp & extra archival cans bridging the tops of the two archive cabinets.
    m.apply(v(2.30, 1.71, -6.48), yaw(0.08), |m| {
        m.turn(
            BRONZE_AGED,
            V::ZERO,
            16,
            &[(0., 0.), (0.082, 0.), (0.072, 0.022), (0.02, 0.045)],
        );
        m.arc(
            BRASS,
            [
                v(0., 0.04, 0.),
                v(0., 0.34, -0.05),
                v(0., 0.44, 0.09),
                v(0., 0.38, 0.18),
            ],
            0.008,
            0.007,
            10,
        );
        m.apply(v(0., 0.36, 0.18), Quat::from_rotation_x(0.35), |m| {
            m.turn(
                ENAMEL_GREEN,
                V::ZERO,
                18,
                &[
                    (0., 0.055),
                    (0.095, 0.004),
                    (0.11, -0.036),
                    (0.10, -0.036),
                    (0., 0.032),
                ],
            );
            m.ring(BRASS, V::Y * -0.035, 0.108, 0.004, 18);
            m.oval(WARM_BULB, V::Y * -0.006, v(0.028, 0.036, 0.028), 10);
        });
    });
    // Open slatted wooden crate holding darkroom bottles & stacked cans under the enlarger desk.
    m.apply(v(0.46, 0., -1.70), yaw(-0.22), |m| {
        m.block(OAK, v(0., 0.012, 0.), v(0.36, 0.018, 0.28), 0.004);
        for sx in [-1., 1.] {
            for sz in [-1., 1.] {
                m.block(
                    WALNUT,
                    v(sx * 0.165, 0.11, sz * 0.125),
                    v(0.026, 0.22, 0.026),
                    0.004,
                );
            }
        }
        for sy in [0.068, 0.168] {
            for sz in [-1., 1.] {
                m.block(OAK, v(0., sy, sz * 0.132), v(0.36, 0.048, 0.014), 0.003);
            }
            for sx in [-1., 1.] {
                m.block(OAK, v(sx * 0.172, sy, 0.), v(0.014, 0.048, 0.26), 0.003);
            }
        }
        for (dx, dz, bh) in [
            (-0.095, -0.055, 0.24),
            (0.015, -0.05, 0.21),
            (0.105, -0.04, 0.25),
            (-0.04, 0.055, 0.22),
            (0.08, 0.05, 0.19),
        ] {
            m.disc(AMBER, v(dx, 0.022 + bh * 0.5, dz), 0.036, bh, 12);
            m.disc(
                PAPER_AGED,
                v(dx, 0.022 + bh * 0.45, dz),
                0.037,
                bh * 0.34,
                12,
            );
            m.disc(IRON, v(dx, 0.022 + bh + 0.014, dz), 0.015, 0.026, 10);
        }
    });
    can_stack(m, v(0.18, 0., -1.78), 3, 0.064, seed + 83);
    // Brass waste bin with crumpled silver test strips beside enlarger leg.
    m.turn(
        BRONZE_AGED,
        v(-0.52, 0., -1.82),
        14,
        &[
            (0., 0.),
            (0.105, 0.),
            (0.132, 0.28),
            (0.122, 0.28),
            (0.095, 0.02),
            (0., 0.02),
        ],
    );
    m.ring(BRASS, v(-0.52, 0.28, -1.82), 0.132, 0.006, 16);
    if !m.distant {
        // Film cans, open contact-sheet portfolios & negative strips on benches and ledges.
        can_stack(m, v(3.96, 0.448, 3.32), 4, 0.068, seed + 5);
        can_stack(m, v(-4.02, 0.448, 1.32), 3, 0.074, seed + 9);
        // Open archival folio with contact sheet on the east bench.
        m.apply(v(3.98, 0.456, 4.18), yaw(-HALF_PI + 0.18), |m| {
            m.block(TRUNK_DARK, V::ZERO, v(0.42, 0.012, 0.30), 0.003);
            m.block(PAPER, v(0., 0.009, 0.), v(0.36, 0.006, 0.25), 0.001);
            m.grid(PRINT, 1, 1, false, |u, t| {
                v((u - 0.5) * 0.32, 0.014, (t - 0.5) * 0.21)
            });
        });
        // Loose film strip & film cans on the west bench.
        m.grid(FILM_DARK, 10, 2, false, |u, t| {
            v(
                -4.02 + (0.5 - t) * 0.04,
                0.454 + 0.01 * (u * PI * 3.).sin().abs(),
                0.84 - u * 0.32,
            )
        });
        // Perimeter sill clutter: terracotta pots, copper watering can, film cans & glass carboys.
        watering_can(m, v(4.84, 0.38, -4.15), -1.2);
        watering_can(m, v(-4.84, 0.38, 5.25), 1.8);
        for (p, sc) in [
            (v(4.86, 0.38, -1.35), 0.95),
            (v(4.84, 0.38, -1.05), 0.72),
            (v(-4.85, 0.38, -3.15), 1.05),
            (v(-4.85, 0.38, 2.85), 0.82),
            (v(4.84, 0.38, 5.10), 0.90),
        ] {
            terracotta_pot(m, p, sc);
        }
        can_stack(m, v(4.82, 0.38, 2.95), 4, 0.062, seed + 51);
        can_stack(m, v(-4.82, 0.38, -0.45), 3, 0.072, seed + 61);
        // Brass drainage grate along the front edge of the water curtain basin.
        m.block(
            BRONZE_AGED,
            v(-0.85, 0.004, -7.14),
            v(2.96, 0.008, 0.14),
            0.002,
        );
        for i in -18..=18 {
            m.block(
                IRON,
                v(-0.85 + i as f32 * 0.078, 0.006, -7.14),
                v(0.024, 0.005, 0.115),
                0.,
            );
        }
        // Visible waterfall light sources: bronze cornice weir trough + twin submerged basin uplights.
        m.block(
            BRONZE_AGED,
            v(-0.85, 2.675, -7.77),
            v(2.68, 0.048, 0.072),
            0.008,
        );
        m.rod(
            WATER_LIGHT,
            v(-2.12, 2.648, -7.76),
            v(0.42, 2.648, -7.76),
            0.016,
            0.016,
            8,
        );
        for sx in [-1.45, -0.25] {
            m.apply(v(sx, 0.21, -7.42), Quat::from_rotation_x(-0.42), |m| {
                m.disc(BRONZE_AGED, V::ZERO, 0.064, 0.072, 14);
                m.ring(BRASS, V::Y * 0.036, 0.062, 0.007, 14);
                m.disc(WATER_LIGHT, V::Y * 0.034, 0.048, 0.008, 12);
            });
        }
        // Uneven wind-blown fallen leaves scattered around all four conservatory tree planters.
        leaf_scatter(m, v(-3.79, 0., -4.55), 22, 0.56, 1.65, seed + 101);
        leaf_scatter(m, v(3.86, 0., -2.75), 24, 0.56, 1.75, seed + 137);
        leaf_scatter(m, v(3.81, 0., 6.79), 18, 0.56, 1.55, seed + 173);
        leaf_scatter(m, v(-3.76, 0., 6.69), 18, 0.56, 1.55, seed + 199);
    }
}
