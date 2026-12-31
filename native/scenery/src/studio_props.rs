//! The same instruments can dress a station, a hotel or a darkroom.
use crate::model::*;
const WOOD: Finish = surface("walnut", 0x674236, 36, 5);
const LEATHER: Finish = surface("leather", 0x35403a, 64, 8);
const PARCHMENT: Finish = surface("linen", 0xecdebb, 62, 2);
const FRAME: Finish = surface("enamel", 0x26212b, 43, 35);
const RUBY: Finish = surface("headlamp", 0xfc3015, 28, 6).lit(18);
const PEWTER: Finish = surface("steel", 0x74727a, 22, 72);
const REFLECT: Finish = surface("mirror", 0x99acbc, 4, 96);
const PRINT: Finish = surface("silverprint", 0xb49778, 51, 3);
const NEGATIVE: Finish = surface("negative", 0x5c7994, 15, 53);
const ENAMEL_TRAY: Finish = surface("enamel", 0xcfc4ad, 30, 4);
const TRAY_RIM: Finish = surface("enamel", 0x1a2a36, 26, 8);
const BATH: Finish = surface("auto glass", 0x0b1a20, 5, 42).alpha(84);
const AMBER_BOTTLE: Finish = surface("auto glass", 0x5a270b, 10, 26).alpha(86);
const TIN: Finish = surface("steel", 0xb4b6b2, 34, 82);
const RED_LABEL: Finish = surface("linen", 0x942921, 70, 0);
const SHADE_GREEN: Finish = surface("enamel", 0x185842, 22, 16);
const WARM_BULB: Finish = surface("opal", 0xffd58e, 24, 4).lit(22);
const FOLDER: Finish = surface("linen", 0xcfb482, 74, 0);
const FILM_CELL: Finish = surface("auto glass", 0x1a1e25, 16, 28).alpha(86);

/// A hollow rolled-rim darkroom developing tray filled with glossy bath liquid.
fn tray(m: &mut Model, c: V, w: f32, d: f32, h: f32, submerged_print: bool) {
    let wall = 0.014;
    // Tray bottom recessed below the walls.
    m.block(ENAMEL_TRAY, c + V::Y * 0.008, v(w - 0.01, 0.012, d - 0.01), 0.003);
    for s in [-1., 1.] {
        // Side walls + rounded dark-blue rolled enamel lip.
        m.block(
            ENAMEL_TRAY,
            c + v(s * (w * 0.5 - wall * 0.5), h * 0.5, 0.),
            v(wall, h, d),
            0.005,
        );
        m.block(
            ENAMEL_TRAY,
            c + v(0., h * 0.5, s * (d * 0.5 - wall * 0.5)),
            v(w, h, wall),
            0.005,
        );
        m.rod(
            TRAY_RIM,
            c + v(s * (w * 0.5), h, -d * 0.5),
            c + v(s * (w * 0.5), h, d * 0.5),
            0.008,
            0.008,
            8,
        );
        m.rod(
            TRAY_RIM,
            c + v(-w * 0.5, h, s * (d * 0.5)),
            c + v(w * 0.5, h, s * (d * 0.5)),
            0.008,
            0.008,
            8,
        );
    }
    if submerged_print {
        m.apply(
            c + v(-0.012, 0.019, 0.015),
            Quat::from_rotation_y(0.14) * Quat::from_rotation_x(-HALF_PI),
            |m| paper(m, V::ZERO, 0.58, PRINT),
        );
    }
    // Translucent liquid surface with gentle capillary ripples inside the tray.
    let iw = w - 2.4 * wall;
    let id = d - 2.4 * wall;
    let level = h * 0.68;
    m.grid(BATH, 8, 10, false, |u, t| {
        let x = (u - 0.5) * iw;
        let z = (0.5 - t) * id;
        let meniscus = (1. - (2. * u - 1.).powi(4)).min(1. - (2. * t - 1.).powi(4));
        let rip = 0.0014 * (x * 42. + z * 31.).sin() * meniscus;
        c + v(x, level + rip + 0.003 * (1. - meniscus), z)
    });
}

fn film_can(m: &mut Model, c: V, r: f32, h: f32, label: Finish, open: bool) {
    m.disc(TIN, c + V::Y * (h * 0.5), r, h, 20);
    m.disc(label, c + V::Y * (h * 0.5), r + 0.0008, h * 0.54, 18);
    if open {
        // Lid resting slightly tilted beside the open canister with dark film spool inside.
        m.disc(INK, c + V::Y * (h - 0.002), r * 0.86, 0.004, 16);
        m.disc(FILM_CELL, c + V::Y * (h * 0.72), r * 0.74, h * 0.45, 16);
        m.disc(BRONZE, c + V::Y * (h * 0.92), r * 0.24, 0.008, 12);
        m.apply(
            c + v(r * 1.45, 0.009, r * 0.55),
            Quat::from_rotation_z(0.12),
            |m| {
                m.disc(TIN, V::ZERO, r * 1.04, 0.011, 18);
                m.ring(BRONZE, V::Y * 0.004, r * 1.02, 0.002, 16);
            },
        );
    } else {
        m.disc(TIN, c + V::Y * (h - 0.006), r * 1.04, 0.013, 20);
        m.ring(PEWTER, c + V::Y * (h + 0.001), r * 0.88, 0.002, 18);
    }
}

fn reagent_bottle(m: &mut Model, c: V, scale: f32, label_tint: Finish) {
    m.turn(
        AMBER_BOTTLE,
        c,
        16,
        &[
            (0., 0.),
            (0.036 * scale, 0.),
            (0.039 * scale, 0.008 * scale),
            (0.039 * scale, 0.125 * scale),
            (0.032 * scale, 0.148 * scale),
            (0.015 * scale, 0.168 * scale),
            (0.015 * scale, 0.194 * scale),
            (0.018 * scale, 0.198 * scale),
            (0., 0.198 * scale),
        ],
    );
    m.disc(FRAME, c + V::Y * (0.205 * scale), 0.017 * scale, 0.021 * scale, 14);
    m.disc(label_tint, c + V::Y * (0.072 * scale), 0.040 * scale, 0.068 * scale, 16);
    m.disc(INK, c + V::Y * (0.082 * scale), 0.0405 * scale, 0.008 * scale, 14);
}

/// A compact brass desk lamp with a hooded shade and visible glowing bulb.
fn desk_lamp(m: &mut Model, c: V, yaw: f32, shade: Finish) {
    m.apply(c, Quat::from_rotation_y(yaw), |m| {
        m.turn(
            BRONZE,
            V::ZERO,
            20,
            &[
                (0., 0.),
                (0.078, 0.),
                (0.081, 0.014),
                (0.062, 0.026),
                (0.022, 0.042),
                (0.012, 0.056),
            ],
        );
        m.ring(GOLD, V::Y * 0.014, 0.079, 0.003, 18);
        m.arc(
            GOLD,
            [
                v(0., 0.05, 0.),
                v(0., 0.32, -0.04),
                v(0., 0.44, 0.08),
                v(0., 0.38, 0.155),
            ],
            0.008,
            0.007,
            12,
        );
        let head = v(0., 0.355, 0.155);
        m.apply(head, Quat::from_rotation_x(0.32), |m| {
            m.turn(
                shade,
                V::ZERO,
                22,
                &[
                    (0., 0.055),
                    (0.028, 0.048),
                    (0.088, 0.005),
                    (0.104, -0.036),
                    (0.098, -0.038),
                    (0.076, 0.002),
                    (0., 0.032),
                ],
            );
            m.ring(GOLD, V::Y * -0.035, 0.103, 0.004, 22);
            m.oval(WARM_BULB, V::Y * -0.006, v(0.026, 0.034, 0.026), 12);
        });
    });
}

fn table(m: &mut Model, w: f32, d: f32, h: f32, left_open: f32) {
    for x in [-1., 1.] {
        for z in [-1., 1.] {
            let leg = v(x * (w / 2. - 0.077), 0., z * (d / 2. - 0.071));
            m.turn(
                WOOD,
                leg,
                12,
                &[
                    (0.033, 0.),
                    (0.034, 0.042),
                    (0.021, 0.094),
                    (0.037, h - 0.311),
                    (0.044, h - 0.277),
                    (0.032, h - 0.24),
                    (0.052, h - 0.211),
                    (0.049, h - 0.065),
                ],
            );
            for (y, r) in [(0.028, 0.035), (h - 0.264, 0.042), (h - 0.189, 0.05)] {
                m.ring(GOLD, leg + V::Y * y, r, 0.005, 10);
            }
        }
    }
    m.block(
        WOOD,
        V::Y * (h - 0.112),
        v(w - 0.055, 0.154, d - 0.046),
        0.017,
    );
    m.block(
        BRONZE,
        V::Y * (h - 0.043),
        v(w - 0.012, 0.021, d - 0.012),
        0.006,
    );
    m.block(WOOD, V::Y * (h - 0.017), v(w, 0.034, d), 0.011);
    m.block(
        LEATHER,
        V::Y * (h - 0.002),
        v(w - 0.123, 0.007, d - 0.129),
        0.003,
    );
    m.solid(V::Y * (h / 2.), v(w, h, d));
    for s in [-1., 1.] {
        let pull = if s < 0. { left_open } else { 0. };
        let dw = (w - 0.131) * 0.5;
        let p = v(s * (w - 0.118) * 0.25, h - 0.113, d * 0.5 - 0.016 + pull);
        if pull > 0.01 {
            // Drawer box sides, bottom, and archival folders/prints peeking out.
            m.block(INK, p - v(0., 0.045, pull * 0.5 + 0.02), v(dw - 0.02, 0.014, pull + 0.06), 0.002);
            for side in [-1., 1.] {
                m.block(
                    WOOD,
                    p + v(side * (dw * 0.46), 0., -pull * 0.5 - 0.01),
                    v(0.014, 0.102, pull + 0.05),
                    0.003,
                );
            }
            m.block(
                FOLDER,
                p + v(-0.02, -0.024, -pull * 0.45),
                v(dw * 0.72, 0.012, pull * 0.85 + 0.04),
                0.002,
            );
            m.apply(
                p + v(0.03, -0.012, -pull * 0.35),
                Quat::from_rotation_y(0.11) * Quat::from_rotation_x(-HALF_PI),
                |m| paper(m, V::ZERO, 0.46, PRINT),
            );
        }
        m.block(BRONZE, p, v(dw, 0.129, 0.012), 0.004);
        m.block(
            WOOD,
            p + V::Z * 0.007,
            v((w - 0.158) * 0.5, 0.113, 0.011),
            0.004,
        );
        m.rod(BRONZE, p, p + V::Z * 0.041, 0.011, 0.007, 9);
        m.oval(GOLD, p + V::Z * 0.046, v(0.021, 0.021, 0.015), 11);
    }
}
pub(crate) fn bell(m: &mut Model, _seed: u32, f: Form) {
    let h = 0.941;
    table(m, f.width, f.depth, h, 0.07);
    let p = v(0.114, h + 0.002, 0.051);
    m.turn(
        FRAME,
        p,
        38,
        &[
            (0., 0.),
            (0.166, 0.),
            (0.166, 0.023),
            (0.136, 0.038),
            (0.13, 0.044),
            (0., 0.044),
        ],
    );
    m.ring(GOLD, p + V::Y * 0.011, 0.166, 0.006, 29);
    m.turn(
        GOLD,
        p,
        32,
        &[
            (0.022, 0.04),
            (0.021, 0.081),
            (0.118, 0.053),
            (0.141, 0.056),
            (0.141, 0.083),
            (0.135, 0.105),
            (0.124, 0.132),
            (0.104, 0.157),
            (0.072, 0.181),
            (0.053, 0.19),
            (0.016, 0.193),
            (0.01, 0.226),
            (0.046, 0.229),
            (0.046, 0.243),
            (0.011, 0.254),
            (0., 0.254),
        ],
    );
    m.ring(BRONZE, p + V::Y * 0.063, 0.142, 0.006, 26);
    // Banker's lamp on the porter's desk casting a warm pool onto the ledger & bell.
    desk_lamp(m, v(0.39, h, -0.18), -0.45, SHADE_GREEN);
    // Stacked railway tickets and a small brass inkwell beside the ledger.
    if !m.distant {
        for j in 0..5 {
            m.apply(
                v(-0.04 + j as f32 * 0.003, h + 0.004 + j as f32 * 0.003, 0.21),
                Quat::from_rotation_y(0.12 * (j as f32 - 2.)),
                |m| {
                    m.block(FOLDER, V::ZERO, v(0.088, 0.003, 0.044), 0.0005);
                    m.block(RED_LABEL, v(-0.028, 0.0018, 0.), v(0.014, 0.001, 0.036), 0.);
                },
            );
        }
        m.disc(AMBER_BOTTLE, v(-0.04, h + 0.022, -0.17), 0.026, 0.042, 12);
        m.disc(GOLD, v(-0.04, h + 0.046, -0.17), 0.016, 0.011, 12);
    }
    m.apply(
        v(-0.249, h + 0.003, -0.02),
        Quat::from_rotation_y(-0.221),
        |m| {
            m.block(BRONZE, V::Y * 0.019, v(0.284, 0.036, 0.391), 0.006);
            m.block(PARCHMENT, V::Y * 0.043, v(0.264, 0.03, 0.374), 0.004);
            for i in 0..12 {
                m.block(
                    INK,
                    v(0.002, 0.0584, -0.123 + i as f32 * 0.022),
                    v(0.216, 0.001, 0.001),
                    0.,
                );
            }
            m.rod(
                FRAME,
                v(-0.102, 0.063, 0.089),
                v(0.06, 0.064, -0.099),
                0.008,
                0.008,
                8,
            );
            m.rod(
                GOLD,
                v(0.06, 0.064, -0.099),
                v(0.08, 0.064, -0.119),
                0.008,
                0.001,
                8,
            );
        },
    );
}

fn paper(m: &mut Model, c: V, scale: f32, finish: Finish) {
    let w = 0.358 * scale;
    let h = 0.247 * scale;
    m.block(PARCHMENT, c, v(w, h, 0.004), 0.001);
    m.grid(finish, 1, 1, false, |s, t| {
        c + v((s - 0.5) * w * 0.924, (t - 0.5) * h * 0.882, 0.0023)
    });
}

/// Damp darkroom photographic paper with a subtle parabolic curl.
fn curled_print(m: &mut Model, scale: f32, finish: Finish, curl: f32) {
    let w = 0.34 * scale;
    let h = 0.24 * scale;
    let pt = |u: f32, t: f32, off: f32| {
        let x = (u - 0.5) * w;
        let y = (t - 0.5) * h;
        let bow = curl * ((1. - t).powi(2) + 0.35 * (2. * u - 1.).powi(2));
        v(x, y, bow + off)
    };
    m.grid(PARCHMENT, 6, 6, false, |u, t| pt(u, t, 0.));
    m.grid(PARCHMENT, 6, 6, false, |u, t| pt(1. - u, t, -0.0022));
    m.grid(finish, 6, 6, false, |u, t| {
        let mu = 0.04 + 0.92 * u;
        let mt = 0.06 + 0.88 * t;
        pt(mu, mt, 0.0018)
    });
}

pub(crate) fn enlarger(m: &mut Model, _seed: u32, f: Form) {
    let h = 0.91;
    table(m, f.width, f.depth, h, 0.11);
    let o = V::Y * h;
    m.block(FRAME, o + V::Y * 0.026, v(0.711, 0.052, 0.726), 0.009);
    // Brass easel masking blades framing the glass negative plate.
    m.block(PEWTER, o + V::Y * 0.056, v(0.633, 0.013, 0.589), 0.005);
    for (x, z, dx, dz) in [
        (0., 0.26, 0.56, 0.022),
        (0., -0.14, 0.56, 0.022),
        (-0.27, 0.06, 0.022, 0.42),
        (0.27, 0.06, 0.022, 0.42),
    ] {
        m.block(GOLD, o + v(x, 0.068, z), v(dx, 0.005, dz), 0.001);
    }
    m.apply(
        o + v(0., 0.066, 0.06),
        Quat::from_rotation_x(-HALF_PI),
        |m| paper(m, V::ZERO, 1.384, NEGATIVE),
    );
    m.block(
        FRAME,
        o + v(0., 0.574, -0.33),
        v(0.107, 1.076, 0.051),
        0.007,
    );
    for x in [-0.037, 0.037] {
        m.rod(
            STEEL,
            o + v(x, 0.029, -0.294),
            o + v(x, 1.127, -0.294),
            0.009,
            0.009,
            8,
        );
    }
    m.block(
        PEWTER,
        o + v(0., 0.867, -0.131),
        v(0.121, 0.107, 0.361),
        0.011,
    );
    // Brass carriage crank & knurled focus wheel on the enlarger column.
    m.apply(
        o + v(0.088, 0.867, -0.18),
        Quat::from_rotation_z(HALF_PI),
        |m| {
            m.rod(STEEL, -V::Y * 0.03, V::Y * 0.04, 0.009, 0.009, 8);
            m.disc(GOLD, V::Y * 0.042, 0.036, 0.014, 18);
            m.ring(BRONZE, V::Y * 0.042, 0.036, 0.003, 16);
        },
    );
    let head = o + v(0., 0.681, 0.033);
    m.turn(
        FRAME,
        head,
        24,
        &[
            (0., -0.209),
            (0.073, -0.206),
            (0.073, -0.082),
            (0.131, -0.042),
            (0.124, 0.),
            (0.111, 0.089),
            (0.162, 0.15),
            (0.166, 0.334),
            (0.139, 0.387),
            (0.097, 0.421),
            (0.038, 0.434),
            (0., 0.434),
        ],
    );
    // Negative carrier plate protruding from the enlarger stage with brass handle.
    m.block(PEWTER, head + v(0.02, 0.138, 0.01), v(0.32, 0.014, 0.18), 0.003);
    m.block(GOLD, head + v(0.185, 0.138, 0.01), v(0.024, 0.018, 0.08), 0.004);
    for (r, y) in [
        (0.078, -0.178),
        (0.081, -0.085),
        (0.157, 0.146),
        (0.167, 0.317),
        (0.141, 0.387),
    ] {
        m.ring(STEEL, head + V::Y * y, r, 0.01, 22);
    }
    for k in 0..7 {
        m.ring(FRAME, head + V::Y * (0.018 * k as f32), 0.126, 0.014, 19);
    }
    m.disc(RUBY, head - V::Y * 0.211, 0.061, 0.01, 14);
    // Swing-out brass safelight filter arm hanging beneath the lens stage.
    m.rod(
        GOLD,
        head + v(-0.088, -0.165, 0.04),
        head + v(-0.088, -0.235, 0.065),
        0.005,
        0.005,
        6,
    );
    m.ring(BRONZE, head + v(-0.125, -0.235, 0.085), 0.036, 0.004, 14);
    m.disc(RUBY, head + v(-0.125, -0.235, 0.085), 0.032, 0.004, 14);
    m.arc(
        FRAME,
        [
            o + v(0., 1.10, 0.),
            o + v(0.487, 1.335, 0.),
            o + v(0.595, -0.296, -0.384),
            o + v(0.637, 0.11, -0.191),
        ],
        0.009,
        0.009,
        16,
    );
    // Real hollow rolled-rim enamel darkroom trays filled with glossy developer/fixer liquid.
    tray(m, o + v(-0.575, 0.003, 0.085), 0.30, 0.43, 0.052, true);
    tray(m, o + v(0.575, 0.003, 0.085), 0.30, 0.43, 0.052, false);
    if !m.distant {
        // Bamboo/brass darkroom print tongs resting diagonally across the right tray rim.
        let tong_base = o + v(0.48, 0.059, 0.19);
        m.rod(WOOD, tong_base, tong_base + v(0.19, -0.006, -0.09), 0.005, 0.004, 6);
        m.rod(WOOD, tong_base, tong_base + v(0.175, -0.006, -0.13), 0.005, 0.004, 6);
        m.oval(RUBY, tong_base + v(0.182, -0.006, -0.11), v(0.011, 0.008, 0.016), 6);
        // Stacked round tin film canisters & open film spool at rear-left.
        film_can(m, o + v(-0.46, 0.003, -0.26), 0.056, 0.026, RED_LABEL, false);
        film_can(m, o + v(-0.455, 0.029, -0.255), 0.054, 0.024, PARCHMENT, false);
        film_can(m, o + v(-0.62, 0.003, -0.21), 0.044, 0.032, FOLDER, true);
        // Amber glass developer and fixer bottles with cream labels at rear-right.
        reagent_bottle(m, o + v(0.46, 0.003, -0.27), 1.05, PARCHMENT);
        reagent_bottle(m, o + v(0.56, 0.003, -0.24), 0.86, RED_LABEL);
        reagent_bottle(m, o + v(0.65, 0.003, -0.28), 0.94, FOLDER);
        // Darkroom mechanical timer with angled brass bezel & cream dial.
        m.apply(
            o + v(-0.43, 0.056, 0.34),
            Quat::from_rotation_y(0.32) * Quat::from_rotation_x(-0.26),
            |m| {
                m.block(FRAME, V::ZERO, v(0.106, 0.116, 0.054), 0.012);
                m.apply(V::Z * 0.029, Quat::from_rotation_x(HALF_PI), |m| {
                    m.disc(PARCHMENT, V::ZERO, 0.042, 0.004, 18);
                    m.ring(GOLD, V::Y * 0.002, 0.044, 0.004, 18);
                });
                m.rod(INK, v(0., 0., 0.033), v(0.022, 0.028, 0.033), 0.002, 0.001, 5);
            },
        );
        // Scattered contact sheet peeking from under the easel.
        m.apply(
            o + v(0.31, 0.006, 0.34),
            Quat::from_rotation_y(-0.24) * Quat::from_rotation_x(-HALF_PI),
            |m| paper(m, V::ZERO, 0.56, PRINT),
        );
        // Hooded brass darkroom work lamp clamped to back-left edge.
        desk_lamp(m, o + v(-0.71, 0.003, -0.32), 0.58, SHADE_GREEN);
    }
    m.solid(v(0., 1.441, -0.13), v(0.421, 1.054, 0.503));
}
pub(crate) fn prints(m: &mut Model, seed: u32, f: Form) {
    let h = 0.827;
    table(m, f.width, f.depth, h, 0.08);
    let mut rng = Random::new(seed);
    for j in 0..5 {
        let angle = rng.span(-0.46, 0.46);
        let p = v(
            -0.23 + rng.span(-0.07, 0.16),
            h + j as f32 * 0.0055 + 0.005,
            rng.span(-0.10, 0.11),
        );
        m.apply(
            p,
            Quat::from_rotation_y(angle) * Quat::from_rotation_x(-HALF_PI),
            |m| paper(m, V::ZERO, 0.91, PRINT),
        );
    }
    let root = v(0., h + 0.007, -0.23);
    for s in [-1., 1.] {
        let p = root + V::X * s * 0.49;
        m.disc(BRONZE, p, 0.061, 0.015, 12);
        m.rod(GOLD, p, p + V::Y * 0.791, 0.012, 0.012, 8);
        m.oval(GOLD, p + V::Y * 0.791, V::splat(0.027), 8);
    }
    for (tier, (y, shift)) in [(0.726, -0.05), (0.358, 0.05)].into_iter().enumerate() {
        m.rod(
            FRAME,
            root + v(-0.49, y, 0.),
            root + v(0.49, y, 0.),
            0.003,
            0.003,
            6,
        );
        let xs: &[f32] = if m.distant {
            &[-0.23, 0.21]
        } else {
            &[-0.31, 0.01, 0.31]
        };
        for (idx, &x) in xs.iter().enumerate() {
            let center = root + v(x + shift * 0.4, y - 0.128, 0.012);
            let curl = 0.018 + 0.010 * ((idx + tier) % 2) as f32;
            m.apply(
                center,
                Quat::from_rotation_z(rng.span(-0.11, 0.10)),
                |m| {
                    curled_print(m, 0.86, PRINT, curl);
                    // Two-jaw wooden spring clothespin gripping the drying line.
                    m.block(WOOD, v(0., 0.118, 0.008), v(0.018, 0.072, 0.016), 0.004);
                    m.block(WOOD, v(0., 0.118, -0.006), v(0.018, 0.072, 0.010), 0.003);
                    m.rod(
                        STEEL,
                        v(-0.012, 0.116, 0.012),
                        v(0.012, 0.116, 0.012),
                        0.004,
                        0.004,
                        6,
                    );
                },
            );
        }
    }
    let c = v(0.239, h + 0.031, 0.07);
    m.ring(GOLD, c, 0.081, 0.011, 28);
    m.disc(GLASS, c, 0.071, 0.009, 21);
    m.rod(
        WOOD,
        c + v(0.041, 0., 0.066),
        c + v(0.153, 0., 0.171),
        0.021,
        0.013,
        11,
    );
    if !m.distant {
        // Shallow ceramic rinse tray, film cans, contact strip, china marker & studio lamp.
        tray(m, v(0.39, h + 0.003, -0.02), 0.24, 0.30, 0.038, false);
        film_can(m, v(-0.44, h + 0.003, 0.14), 0.046, 0.024, RED_LABEL, false);
        film_can(m, v(-0.435, h + 0.027, 0.145), 0.044, 0.022, PARCHMENT, false);
        // 6-frame dark film negative strip curling across the table front.
        m.grid(FILM_CELL, 10, 2, false, |u, t| {
            let curl = 0.012 * (u * PI * 2.2).sin().abs();
            v(-0.18 + u * 0.26, h + 0.006 + curl, 0.21 + (0.5 - t) * 0.038)
        });
        // Red grease pencil for marking contact sheets.
        m.rod(
            RED_LABEL,
            v(0.06, h + 0.009, 0.22),
            v(0.19, h + 0.009, 0.18),
            0.005,
            0.005,
            6,
        );
        m.rod(
            WOOD,
            v(0.19, h + 0.009, 0.18),
            v(0.21, h + 0.009, 0.174),
            0.005,
            0.001,
            6,
        );
        desk_lamp(m, v(-0.45, h + 0.003, -0.14), 0.62, BRONZE);
    }
}
pub(crate) fn mirror(m: &mut Model, _seed: u32, f: Form) {
    let h = f.height;
    for s in [-1., 1.] {
        let x = s * 0.542;
        m.turn(
            WOOD,
            V::X * x,
            19,
            &[
                (0.064, 0.064),
                (0.073, 0.103),
                (0.058, 0.139),
                (0.037, 0.237),
                (0.036, 1.13),
                (0.057, 1.18),
                (0.045, 1.211),
                (0.033, 1.38),
                (0.019, 1.466),
                (0., 1.49),
            ],
        );
        for z in [-1., 1.] {
            m.arc(
                WOOD,
                [
                    v(x, 0.16, 0.),
                    v(x, 0.082, 0.),
                    v(x, 0.158, 0.212 * z),
                    v(x, 0.025, 0.32 * z),
                ],
                0.036,
                0.026,
                8,
            );
            m.oval(BRONZE, v(x, 0.019, 0.32 * z), v(0.031, 0.019, 0.045), 9);
        }
        m.rod(
            GOLD,
            v(0.431 * s, 1.19, 0.),
            v(0.653 * s, 1.19, 0.),
            0.021,
            0.021,
            10,
        );
        m.oval(GOLD, v(0.542 * s, 1.486, 0.), V::splat(0.047), 11);
    }
    let p = V::Y * 1.19;
    m.apply(p, Quat::from_rotation_x(-0.053), |m| {
        let r = (h - 1.191) / 2.;
        let point = |t: f32| v((TAU * t).sin() * 0.482, (TAU * t).cos() * r * 2., 0.);
        m.tube(WOOD, 9, 72, |t| (point(t), 0.05));
        m.tube(GOLD, 7, 72, |t| (point(t) - V::Z * 0.045, 0.012));
        m.tube(GOLD, 7, 72, |t| (point(t) + V::Z * 0.045, 0.012));
        m.grid(REFLECT, 56, 1, true, |s, t| {
            point(1. - s) * (1. - t) + V::Z * 0.012
        });
    });
    m.solid(v(0., h * 0.5, 0.), v(1.142, h, 0.268));
}

pub(crate) fn cabinet(m: &mut Model, seed: u32, f: Form) {
    let (w, h, d) = (f.width, f.height, f.depth);
    m.solid(v(0., h * 0.5, 0.), v(w, h, d));
    m.block(
        WOOD,
        V::Y * (h * 0.5),
        v(w - 0.045, h - 0.084, d - 0.036),
        0.02,
    );
    for y in [0.046, h - 0.046] {
        m.block(WOOD, V::Y * y, v(w, 0.092, d), 0.011);
        m.block(
            GOLD,
            V::Y * (y + 0.005),
            v(w + 0.006, 0.009, d + 0.003),
            0.003,
        );
    }
    let step = (h - 0.248) / f.repeat as f32;
    for j in 0..f.repeat {
        for col in -1..=1 {
            let hero_open = seed % 2 == 1 && col == 0 && j == 5;
            // Leave a few archive drawers naturally ajar even when the hero drawer is closed.
            let ajar = if hero_open {
                0.23
            } else if col == -1 && j == 6 {
                0.135
            } else if col == 1 && j == 3 {
                0.088
            } else if col == 0 && j == 2 && seed.is_multiple_of(2) {
                0.064
            } else {
                0.
            };
            let p = v(
                (w - 0.113) / 3. * col as f32,
                0.124 + step * (j as f32 + 0.5),
                0.5 * d + ajar,
            );
            if hero_open {
                m.solid(p - v(0., 0., 0.111), v(0.38, step, 0.269));
            }
            if ajar > 0.01 {
                let depth = ajar + 0.055;
                m.block(
                    INK,
                    p - v(0., step * 0.41, depth * 0.5 + 0.01),
                    v(0.351, 0.022, depth),
                    0.005,
                );
                for x in [-0.174, 0.174] {
                    m.block(
                        WOOD,
                        p + v(x, 0., -depth * 0.5),
                        v(0.018, step * 0.84, depth),
                        0.004,
                    );
                }
                if hero_open {
                    m.apply(
                        p - v(0., 0.04, 0.141),
                        Quat::from_rotation_x(-HALF_PI),
                        |m| paper(m, V::ZERO, 0.805, PRINT),
                    );
                } else {
                    // Archival manila folders, contact sheets and film rolls inside ajar drawers.
                    m.block(
                        FOLDER,
                        p - v(0.02, 0.025, depth * 0.45),
                        v(0.28, 0.022, depth * 0.82),
                        0.003,
                    );
                    m.apply(
                        p - v(-0.015, 0.004, depth * 0.36),
                        Quat::from_rotation_y(0.08 * col as f32) * Quat::from_rotation_x(-HALF_PI),
                        |m| paper(m, V::ZERO, 0.62, PRINT),
                    );
                }
            }
            m.block(FRAME, p, v((w - 0.128) / 3., step - 0.005, 0.042), 0.008);
            m.block(
                WOOD,
                p + V::Z * 0.018,
                v((w - 0.171) / 3., step - 0.019, 0.026),
                0.006,
            );
            m.block(
                BRONZE,
                p + v(0., 0.021, 0.039),
                v(0.152, 0.041, 0.015),
                0.004,
            );
            m.block(
                if (j + col) % 3 == 0 { FOLDER } else { PARCHMENT },
                p + v(0., 0.021, 0.048),
                v(0.119, 0.022, 0.004),
                0.001,
            );
            if !m.distant {
                m.block(
                    INK,
                    p + v(-0.01, 0.023, 0.0505),
                    v(0.072 + 0.018 * ((j + col.abs()) % 2) as f32, 0.0024, 0.001),
                    0.,
                );
            }
            m.arc(
                GOLD,
                [
                    p + v(-0.06, -0.024, 0.028),
                    p + v(-0.061, -0.02, 0.081),
                    p + v(0.061, -0.02, 0.081),
                    p + v(0.06, -0.024, 0.028),
                ],
                0.007,
                0.007,
                10,
            );
        }
    }
    // Archival boxes, film canisters and rolled prints resting on top of the cabinet.
    if !m.distant {
        let top = h;
        m.apply(v(-0.34, top + 0.058, -0.04), Quat::from_rotation_y(0.09), |m| {
            m.block(FOLDER, V::ZERO, v(0.34, 0.116, 0.27), 0.008);
            m.block(BRONZE, v(0., 0., 0.138), v(0.11, 0.042, 0.008), 0.002);
            m.block(PARCHMENT, v(0., 0., 0.142), v(0.088, 0.026, 0.004), 0.001);
        });
        m.apply(v(-0.32, top + 0.168, -0.02), Quat::from_rotation_y(-0.14), |m| {
            m.block(LEATHER, V::ZERO, v(0.28, 0.104, 0.24), 0.008);
            m.block(PARCHMENT, v(0., 0., 0.122), v(0.082, 0.024, 0.004), 0.001);
        });
        film_can(m, v(0.26, top, 0.06), 0.082, 0.028, RED_LABEL, false);
        film_can(m, v(0.27, top + 0.028, 0.05), 0.078, 0.026, PARCHMENT, false);
        film_can(m, v(0.42, top, -0.06), 0.056, 0.032, FOLDER, true);
        // Rolled contact prints secured with twine.
        for (dz, yaw) in [(0.11, 0.16), (0.04, -0.08)] {
            m.apply(v(0.02, top + 0.026, dz), Quat::from_rotation_y(yaw), |m| {
                m.rod(PARCHMENT, v(-0.15, 0., 0.), v(0.15, 0., 0.), 0.024, 0.024, 12);
                m.rod(RED_LABEL, v(-0.01, 0., 0.), v(0.01, 0., 0.), 0.0255, 0.0255, 10);
            });
        }
    }
}
pub(crate) fn safelight(m: &mut Model, _seed: u32, f: Form) {
    let h = f.height;
    m.turn(
        FRAME,
        V::ZERO,
        29,
        &[
            (0., 0.),
            (0.251, 0.),
            (0.272, 0.027),
            (0.26, 0.059),
            (0.185, 0.083),
            (0.089, 0.099),
            (0.037, 0.228),
            (0.032, h - 0.51),
            (0.056, h - 0.449),
            (0.098, h - 0.405),
            (0.198, h - 0.38),
            (0.184, h - 0.321),
            (0., h - 0.32),
        ],
    );
    m.turn(
        RUBY,
        V::ZERO,
        18,
        &[
            (0.125, h - 0.321),
            (0.132, h - 0.109),
            (0.093, h - 0.068),
            (0., h - 0.061),
        ],
    );
    m.disc(FRAME, V::Y * (h - 0.051), 0.138, 0.061, 21);
    for i in 0..10 {
        let d = radial(i as f32 * TAU / 10.);
        m.rod(
            BRONZE,
            V::Y * (h - 0.34) + d * 0.16,
            V::Y * (h - 0.062) + d * 0.13,
            0.007,
            0.007,
            6,
        );
    }
    for (y, r) in [
        (0.067, 0.222),
        (0.181, 0.055),
        (h - 0.449, 0.061),
        (h - 0.347, 0.19),
        (h - 0.078, 0.145),
    ] {
        m.ring(GOLD, V::Y * y, r, 0.011, 16);
    }
    m.block(BRONZE, v(0., 1.12, 0.032), v(0.113, 0.166, 0.091), 0.016);
    m.block(
        PARCHMENT,
        v(0., 1.122, 0.081),
        v(0.087, 0.123, 0.012),
        0.005,
    );
    m.rod(
        FRAME,
        v(0., 1.14, 0.083),
        v(0., 1.089, 0.132),
        0.008,
        0.017,
        10,
    );
    if !m.distant {
        // Coiled power cable dropping from the switch box to the foot.
        m.arc(
            INK,
            [
                v(0.03, 1.04, 0.02),
                v(0.11, 0.68, -0.05),
                v(-0.08, 0.32, 0.06),
                v(0.14, 0.02, 0.12),
            ],
            0.006,
            0.006,
            14,
        );
        m.ring(INK, v(0.14, 0.014, 0.12), 0.075, 0.007, 16);
    }
    m.solid(V::Y * 0.075, v(0.46, 0.15, 0.46));
    m.solid(V::Y * (h * 0.5), v(0.123, h, 0.123));
}
