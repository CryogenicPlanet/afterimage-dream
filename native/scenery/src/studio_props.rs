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

fn table(m: &mut Model, w: f32, d: f32, h: f32) {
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
        let p = v(s * (w - 0.118) * 0.25, h - 0.113, d * 0.5 - 0.016);
        m.block(BRONZE, p, v((w - 0.131) * 0.5, 0.129, 0.012), 0.004);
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
    table(m, f.width, f.depth, h);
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
pub(crate) fn enlarger(m: &mut Model, _seed: u32, f: Form) {
    let h = 0.91;
    table(m, f.width, f.depth, h);
    let o = V::Y * h;
    m.block(FRAME, o + V::Y * 0.026, v(0.711, 0.052, 0.726), 0.009);
    m.block(PEWTER, o + V::Y * 0.056, v(0.633, 0.013, 0.589), 0.005);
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
    for s in [-1., 1.] {
        let c = o + v(s * 0.592, 0.036, 0.069);
        m.block(IVORY, c, v(0.282, 0.064, 0.424), 0.013);
        m.block(LEATHER, c + V::Y * 0.032, v(0.243, 0.004, 0.39), 0.002);
        m.disc(BRONZE, c + v(0., 0.011, -0.299), 0.049, 0.085, 15);
    }
    m.solid(v(0., 1.441, -0.13), v(0.421, 1.054, 0.503));
}
pub(crate) fn prints(m: &mut Model, seed: u32, f: Form) {
    let h = 0.827;
    table(m, f.width, f.depth, h);
    let mut rng = Random::new(seed);
    for j in 0..4 {
        let angle = rng.span(-0.43, 0.43);
        let p = v(
            -0.209 + rng.span(-0.039, 0.122),
            h + j as f32 * 0.006 + 0.006,
            rng.span(-0.09, 0.069),
        );
        m.apply(
            p,
            Quat::from_rotation_y(angle) * Quat::from_rotation_x(-HALF_PI),
            |m| paper(m, V::ZERO, 0.954, PRINT),
        );
    }
    let root = v(0., h + 0.007, -0.23);
    for s in [-1., 1.] {
        let p = root + V::X * s * 0.49;
        m.disc(BRONZE, p, 0.061, 0.015, 12);
        m.rod(GOLD, p, p + V::Y * 0.791, 0.012, 0.012, 8);
        m.oval(GOLD, p + V::Y * 0.791, V::splat(0.027), 8);
    }
    for (y, shift) in [(0.726, -0.216), (0.349, 0.233)] {
        m.rod(
            FRAME,
            root + v(-0.49, y, 0.),
            root + v(0.49, y, 0.),
            0.003,
            0.003,
            6,
        );
        for x in [-0.232, 0.212] {
            let center = root + v(x + shift * 0.13, y - 0.134, 0.013);
            m.apply(
                center,
                Quat::from_rotation_z(rng.span(-0.113, 0.096)),
                |m| {
                    paper(m, V::ZERO, 1., PRINT);
                    m.block(WOOD, v(0., 0.122, 0.009), v(0.022, 0.083, 0.019), 0.004);
                    m.rod(
                        STEEL,
                        v(-0.014, 0.119, 0.016),
                        v(0.014, 0.119, 0.016),
                        0.005,
                        0.005,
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
            let open = seed % 2 == 1 && col == 0 && j == 5;
            let placed = if open { 0.23 } else { 0. };
            let p = v(
                (w - 0.113) / 3. * col as f32,
                0.124 + step * (j as f32 + 0.5),
                0.5 * d + placed,
            );
            if open {
                m.solid(p - v(0., 0., 0.111), v(0.38, step, 0.269));
                m.block(
                    INK,
                    p - v(0., step * 0.41, 0.145),
                    v(0.351, 0.024, 0.283),
                    0.006,
                );
                m.apply(
                    p - v(0., 0.04, 0.141),
                    Quat::from_rotation_x(-HALF_PI),
                    |m| paper(m, V::ZERO, 0.805, PRINT),
                );
                for x in [-0.174, 0.174] {
                    m.block(
                        WOOD,
                        p + v(x, 0., -0.13),
                        v(0.02, step * 0.84, 0.269),
                        0.004,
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
                PARCHMENT,
                p + v(0., 0.021, 0.048),
                v(0.119, 0.022, 0.004),
                0.001,
            );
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
    m.solid(V::Y * 0.075, v(0.46, 0.15, 0.46));
    m.solid(V::Y * (h * 0.5), v(0.123, h, 0.123));
}
