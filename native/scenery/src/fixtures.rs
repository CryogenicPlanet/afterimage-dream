//! Practical lights in the hotel and the departure concourse.
use crate::model::*;
const CORD: Finish = surface("aged bronze", 0x4b3432, 32, 74);
const OPAL: Finish = surface("opal", 0xffe7b8, 25, 9).lit(18);
const CUT: Finish = surface("prism", 0xbcd4ef, 13, 34).alpha(61).lit(3);
const CRYSTAL: Finish = surface("prism", 0xffe1c4, 11, 42).alpha(73).lit(3);

fn drop(m: &mut Model, at: V, r: f32, length: f32, glass: Finish) {
    // Facets get their own vertices, with bevels at each change of angle.
    let profile = [
        (0., -1.),
        (0.83, -0.73),
        (1., -0.61),
        (0.87, -0.43),
        (0.28, -0.08),
        (0.07, 0.),
    ];
    let n = if m.distant { 4 } else { 7 };
    for j in 0..n {
        let a = TAU * j as f32 / n as f32;
        let b = TAU * (j + 1) as f32 / n as f32;
        let phase = (at.x * 3.7 + at.z * 4.3 + a).cos();
        m.mapped(glass, 1, profile.len() - 1, false, |u, t| {
            let (size, y) = profile[(t * 5.).round() as usize];
            (
                at + mix_axis(a, b, u) * (r * size) + V::Y * (y * length),
                [phase, t],
            )
        });
    }
}
fn mix_axis(a: f32, b: f32, t: f32) -> V {
    radial(a).lerp(radial(b), t)
}
fn pearls(m: &mut Model, a: V, b: V, sag: f32, count: usize, r: f32) {
    let c = |t: f32| a.lerp(b, t) - V::Y * (sag * 4. * t * (1. - t));
    m.tube(CORD, 4, 14, |t| (c(t), 0.0025));
    for j in 0..count {
        if m.distant && j % 3 != 0 {
            continue;
        }
        let p = c((j as f32 + 0.5) / count as f32);
        let s = r * if j % 3 == 0 { 1.32 } else { 1. };
        m.oval(if j % 6 == 0 { GOLD } else { CUT }, p, v(s, s * 1.13, s), 5);
    }
}
pub(crate) fn chandelier(m: &mut Model, seed: u32, f: Form) {
    let mut rng = Random::new(seed);
    let w = f.width * 0.5;
    let chain = V::Y * (f.height - 0.11);
    let main = if seed.is_multiple_of(2) { GOLD } else { BRONZE };
    m.turn(
        main,
        V::ZERO,
        38,
        &[
            (0., 0.237),
            (0.11, 0.245),
            (0.12, 0.282),
            (0.27, 0.31),
            (0.298, 0.35),
            (0.29, 0.383),
            (0.119, 0.431),
            (0.081, 0.57),
            (0.062, 0.723),
            (0.151, 0.83),
            (0.144, 0.861),
            (0.044, 0.94),
            (0.026, 1.45),
            (0.123, 1.535),
            (0.143, 1.566),
            (0.174, 1.577),
            (0.075, 1.617),
            (0., 1.63),
        ],
    );
    m.turn(
        CRYSTAL,
        V::ZERO,
        16,
        &[
            (0.052, 0.87),
            (0.16, 0.99),
            (0.166, 1.057),
            (0.127, 1.152),
            (0.075, 1.243),
            (0.116, 1.343),
            (0.093, 1.42),
            (0.046, 1.5),
        ],
    );
    drop(m, V::Y * 0.253, 0.073, 0.25, CRYSTAL);
    for (y, r) in [
        (0.265, 0.112),
        (0.329, 0.298),
        (0.403, 0.223),
        (0.83, 0.142),
        (1.313, 0.102),
        (1.528, 0.123),
        (1.59, 0.15),
    ] {
        m.ring(GOLD, V::Y * y, r, 0.012, 28);
    }
    m.rod(BRONZE, V::Y * 1.606, chain, 0.011, 0.012, 9);
    for j in 0..7 {
        let p = V::Y * (1.644 + j as f32 * 0.079);
        m.apply(
            p,
            Quat::from_rotation_y(j as f32 * HALF_PI) * Quat::from_rotation_x(HALF_PI),
            |m| m.ring(main, V::ZERO, 0.047, 0.008, 12),
        );
    }
    m.turn(
        main,
        chain,
        28,
        &[
            (0.018, -0.066),
            (0.062, -0.041),
            (0.078, 0.03),
            (0.185, 0.069),
            (0.206, 0.1),
            (0., 0.11),
        ],
    );
    let count = f.repeat;
    for j in 0..count {
        let angle = TAU * j as f32 / count as f32;
        let d = radial(angle);
        let next = radial(angle + TAU / count as f32);
        let cup = V::Y * 0.711 + d * (w - 0.112);
        let crest = V::Y * 1.565 + d * 0.13;
        let bend = d * 0.596 + V::Y * 0.496;
        m.arc(
            main,
            [
                V::Y * 0.358 + d * 0.138,
                d * 0.582 + V::Y * 0.237,
                d * 0.378 + V::Y * 0.693,
                bend,
            ],
            0.029,
            0.017,
            13,
        );
        m.arc(
            main,
            [bend, d * 0.763 + V::Y * 0.328, cup - V::Y * 0.372, cup],
            0.017,
            0.021,
            13,
        );
        m.turn(
            main,
            cup,
            17,
            &[
                (0.013, -0.063),
                (0.039, -0.058),
                (0.033, -0.036),
                (0.086, -0.011),
                (0.088, 0.004),
                (0.035, 0.009),
                (0.033, 0.053),
                (0.011, 0.058),
            ],
        );
        m.ring(CRYSTAL, cup, 0.084, 0.011, 16);
        m.rod(
            IVORY,
            cup + V::Y * 0.051,
            cup + V::Y * 0.173,
            0.027,
            0.024,
            11,
        );
        m.turn(
            OPAL,
            cup,
            11,
            &[
                (0.009, 0.171),
                (0.026, 0.187),
                (0.028, 0.206),
                (0.019, 0.233),
                (0., 0.266),
            ],
        );
        let hoop = V::Y * 0.704 + d * (w - 0.18);
        pearls(m, crest, hoop, 0.179, 26, 0.012);
        pearls(m, hoop, V::Y * 0.704 + next * (w - 0.18), 0.237, 15, 0.014);
        let center = V::Y * 0.467 + (next + d) * 0.5 * (w - 0.18);
        drop(m, center, 0.029, rng.span(0.135, 0.205), CUT);
        drop(m, cup + d * 0.063, 0.024, 0.175, CRYSTAL);
        drop(m, bend, 0.033, 0.195, CRYSTAL);
        let c = V::Y * 0.367 + d * 0.287;
        drop(m, c, 0.023, 0.211, CUT);
        let upper = V::Y * 1.216 + d * 0.497;
        m.arc(
            main,
            [
                V::Y * 0.851 + d * 0.099,
                d * 0.31 + V::Y * 0.664,
                d * 0.486 + V::Y * 1.392,
                upper,
            ],
            0.014,
            0.008,
            12,
        );
        pearls(m, upper, V::Y * 1.216 + next * 0.497, 0.092, 7, 0.0085);
        drop(m, upper, 0.031, rng.span(0.124, 0.199), CRYSTAL);
        if j % 2 == 0 {
            m.oval(OPAL, V::Y * 1.11 + d * 0.204, v(0.031, 0.07, 0.031), 9);
            m.rod(
                main,
                d * 0.17 + V::Y * 0.853,
                V::Y * 1.059 + d * 0.204,
                0.02,
                0.014,
                9,
            );
        }
    }
}
pub(crate) fn sconce(m: &mut Model, seed: u32, f: Form) {
    let finish = if seed.is_multiple_of(3) { GOLD } else { BRONZE };
    let c = v(0., f.height * 0.5, 0.);
    m.block(CORD, c + v(0., 0., 0.014), v(0.156, f.height, 0.028), 0.009);
    m.block(
        finish,
        c + v(0., 0., 0.032),
        v(0.132, f.height - 0.025, 0.013),
        0.005,
    );
    let h = f.height - 0.161;
    for s in [-1., 1.] {
        let base = c + V::Y * (s * h * 0.5);
        m.block(finish, base + V::Z * 0.081, v(0.134, 0.017, 0.135), 0.006);
        for r in [0.041, 0.081, 0.091] {
            let p = base + v(0., s * (r - 0.076), 0.123);
            m.disc(finish, p, r, 0.018, 18);
        }
        m.oval(
            GOLD,
            base + v(0., s * 0.041, 0.123),
            v(0.032, 0.04, 0.032),
            9,
        );
    }
    m.disc(OPAL, c + V::Z * 0.123, 0.062, h, 24);
    for i in 0..f.repeat {
        let p = c + V::Z * 0.123 + radial(TAU * i as f32 / f.repeat as f32) * 0.073;
        m.rod(
            CRYSTAL,
            p - V::Y * (h * 0.46),
            p + V::Y * (h * 0.46),
            0.009,
            0.009,
            6,
        );
    }
    for s in [-1., 1.] {
        m.rod(
            GOLD,
            c + v(s * 0.073, -h * 0.5, 0.143),
            c + v(s * 0.073, h * 0.5, 0.143),
            0.005,
            0.005,
            6,
        );
    }
}
pub(crate) fn clock(m: &mut Model, _seed: u32, f: Form) {
    let r = f.width * 0.5;
    let center = V::Y * r;
    m.apply(center, Quat::from_rotation_x(HALF_PI), |m| {
        m.turn(
            CORD,
            V::ZERO,
            64,
            &[
                (0., -0.137),
                (r - 0.04, -0.132),
                (r - 0.037, -0.117),
                (r, -0.092),
                (r, 0.098),
                (r - 0.019, 0.129),
                (r - 0.044, 0.13),
                (r - 0.068, 0.101),
                (0., 0.098),
            ],
        );
        m.disc(OPAL, V::Y * 0.099, r - 0.056, 0.007, 64);
        for (z, x, thickness) in [
            (0.107, r - 0.009, 0.012),
            (0.127, r - 0.049, 0.009),
            (0.103, r - 0.091, 0.003),
            (0.103, r - 0.231, 0.004),
        ] {
            m.ring(BRONZE, V::Y * z, x, thickness, 66);
        }
    });
    for j in 0..60 {
        let angle = TAU * j as f32 / 60.;
        let thick = if j % 5 == 0 { 0.018 } else { 0.005 };
        let height = if j % 5 == 0 { 0.057 } else { 0.024 };
        m.apply(center, Quat::from_rotation_z(-angle), |m| {
            m.block(INK, v(0., r - 0.129, 0.106), v(thick, height, 0.007), 0.002);
            if j % 5 != 0 {
                return;
            }
            let chars = [
                "XII", "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI",
            ][j / 5];
            let y = r - 0.187;
            let mut x = -chars
                .chars()
                .map(|ch| if ch == 'I' { 0.019 } else { 0.04 })
                .sum::<f32>()
                / 2.;
            for ch in chars.chars() {
                let width = if ch == 'I' { 0.019 } else { 0.04 };
                for dir in [-1., 1.] {
                    let u = x + width * 0.5;
                    let a = if ch == 'I' { u } else { u + dir * 0.015 };
                    let b = if ch == 'X' { u - dir * 0.015 } else { u };
                    m.rod(
                        INK,
                        v(a, y + 0.028, 0.106),
                        v(b, y - 0.028, 0.106),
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
    for (angle, len, z, width) in [(0.783, 0.304, 0.116, 0.023), (-0.92, 0.389, 0.127, 0.014)] {
        m.apply(center, Quat::from_rotation_z(angle), |m| {
            m.block(
                INK,
                v(0., len * 0.5 - 0.044, z),
                v(width, len + 0.088, 0.012),
                0.003,
            );
            m.oval(INK, v(0., len * 0.74, z), v(width * 1.14, 0.044, 0.008), 9);
        });
    }
    m.oval(GOLD, center + V::Z * 0.137, V::splat(0.023), 12);
    m.rod(
        BRONZE,
        center + V::Y * (r - 0.02),
        V::Y * (f.height - 0.055),
        0.044,
        0.048,
        16,
    );
    m.disc(GOLD, V::Y * (f.height - 0.048), 0.098, 0.056, 24);
    m.disc(CORD, V::Y * (f.height - 0.01), 0.159, 0.02, 24);
}
