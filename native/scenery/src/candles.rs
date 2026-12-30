use crate::{blood, model::*};

const WAX: Finish = surface("wax", 0xffe3b6, 46, 0);
const WICK: Finish = surface("char", 0x482421, 90, 1);
const FIRE: Finish = surface("flame", 0xff8e23, 38, 0).lit(32).alpha(72);

pub(crate) fn taper(m: &mut Model, p: V, r: f32, h: f32, seed: u32, fire: bool) {
    let q = p + V::Y * h;
    let top = seed as f32 * 0.73;
    let melt = |a: f32| (a * 3. + top).sin() * 0.055 + (5. * a - 0.6).sin() * 0.046;
    // Pool inside a thin uneven lip. The wax coating runs down from that lip.
    let section = [
        (0., 0.),
        (0.95, 0.),
        (1., 0.012),
        (0.98, 0.77),
        (0.97, 0.985),
        (0.92, 1.),
        (0.73, 0.996),
        (0.61, 0.963),
        (0., 0.956),
    ];
    m.grid(WAX, 22, section.len() - 1, true, |u, t| {
        let i = (t * 8.).round() as usize;
        let (w, y) = section[i];
        let a = TAU * u;
        p + radial(a) * (r * w)
            + V::Y
                * (h * y
                    + if (4..=6).contains(&i) {
                        melt(a) * r
                    } else {
                        0.
                    })
    });
    let mut rng = Random::new(seed);
    for i in 0..if m.distant { 0 } else { 5 } {
        let a = i as f32 * 1.25 + rng.span(0., 0.72);
        let len = rng.span(0.038, 0.32) * h;
        let base = q + V::Y * ((melt(a) - 0.14) * r);
        m.tube(WAX, 5, 7, |t| {
            (
                base + radial(a + 0.032 * (t * 7.).sin()) * (r * 0.95) - V::Y * (t * len),
                r * (0.117 + 0.055 * (8. * t).cos() + 0.095 * t.powi(4)),
            )
        });
        m.oval(
            WAX,
            base + radial(a) * (r * 0.95) - V::Y * len,
            v(0.17, 0.3, 0.17) * r,
            6,
        );
    }
    if !fire {
        return;
    }
    m.rod(
        WICK,
        q - V::Y * (0.05 * h),
        q + v(0.08, 0.44, 0.) * r,
        r * 0.06,
        r * 0.041,
        6,
    );
    for (paint, scale) in [(FIRE, 1.), (LIGHT, 0.63)] {
        m.grid(paint, 9, 8, true, |u, t| {
            let w = (PI * t).sin().max(0.).powf(0.65) * (0.56 - 0.42 * t);
            q + (radial(u * TAU) * w + v(0.29 * t * t * t, 0.08 + 1.89 * t, 0.07 * t)) * (r * scale)
        });
    }
}

pub(crate) fn stand(m: &mut Model, seed: u32, f: Form, with_candles: bool) {
    m.solid(
        V::Y * (f.solid_height * 0.5),
        v(f.width, f.solid_height, f.depth),
    );
    m.turn(
        BRONZE,
        V::ZERO,
        42,
        &[
            (0., 0.),
            (0.205, 0.),
            (0.216, 0.012),
            (0.209, 0.032),
            (0.178, 0.052),
            (0.17, 0.069),
            (0.129, 0.09),
            (0.077, 0.125),
            (0.059, 0.17),
            (0.043, 0.206),
            (0.036, 0.36),
            (0.032, 0.71),
            (0.056, 0.739),
            (0.046, 0.79),
            (0.037, 0.87),
            (0.025, 1.12),
            (0.023, 1.31),
        ],
    );
    for (y, r, t) in [
        (0.022, 0.215, 0.008),
        (0.072, 0.167, 0.006),
        (0.177, 0.063, 0.014),
        (0.22, 0.049, 0.006),
        (0.316, 0.042, 0.009),
        (0.692, 0.036, 0.006),
        (0.749, 0.063, 0.016),
        (0.831, 0.044, 0.008),
        (1.18, 0.03, 0.007),
    ] {
        m.ring(GOLD, V::Y * y, r, t, 28);
    }
    for i in 0..12 {
        let d = radial(TAU * i as f32 / 12.);
        m.arc(
            GOLD,
            [
                d * 0.195 + V::Y * 0.038,
                d * 0.114 + V::Y * 0.096,
                d * 0.115 + V::Y * 0.102,
                d * 0.052 + V::Y * 0.174,
            ],
            0.0045,
            0.002,
            6,
        );
        m.rod(
            GOLD,
            d * 0.042 + V::Y * 0.226,
            d * 0.032 + V::Y * 0.691,
            0.004,
            0.0028,
            5,
        );
    }
    for i in 0..f.repeat {
        let [x, y, z, h] = blood::wick(i).unwrap();
        let at = v(x, y - h, z);
        let sign = x.signum();
        if x.abs() > 0.02 {
            let start = V::Y * (0.74 + 0.53 * (0.36 - x.abs()));
            let end = at - V::Y * 0.091;
            let curve = [
                start,
                start + v(x * 1.42, 0.04, z),
                end - v(0., 0.167, 0.),
                end,
            ];
            m.tube(GOLD, 10, 18, |t| {
                (
                    bezier(curve, t),
                    0.014 + 0.023 * (1. - t).powi(3) + 0.01 * t.powi(8),
                )
            });
            let curl = |t: f32| {
                let a = t * TAU * 0.87;
                end + v(sign * (a.sin() * 0.06 - 0.054), -0.13 + 0.093 * a.cos(), 0.)
            };
            m.tube(BRONZE, 7, 23, |t| (curl(t), mix(0.009, 0.016, t)));
            m.arc(
                GOLD,
                [
                    curl(0.),
                    curl(0.) - V::X * sign * 0.046,
                    end - V::Y * 0.016,
                    end,
                ],
                0.01,
                0.013,
                9,
            );
            m.oval(GOLD, curl(1.), V::splat(0.017), 8);
            let hook = bezier(curve, 0.61);
            m.rod(GOLD, hook, hook - V::Y * 0.059, 0.002, 0.002, 5);
            m.oval(GLASS, hook - V::Y * 0.083, v(0.015, 0.036, 0.015), 7);
        } else {
            m.rod(BRONZE, V::Y * 1.2, at, 0.024, 0.022, 14);
        }
        m.turn(
            GOLD,
            at,
            24,
            &[
                (0., -0.105),
                (0.021, -0.105),
                (0.024, -0.078),
                (0.035, -0.059),
                (0.039, -0.036),
                (0.05, -0.027),
                (0.076, -0.025),
                (0.084, -0.012),
                (0.078, -0.007),
                (0.04, -0.013),
                (0.039, 0.028),
                (0.043, 0.038),
                (0.031, 0.039),
                (0., 0.),
            ],
        );
        m.ring(BRONZE, at + V::Y * 0.015, 0.04, 0.003, 22);
        if with_candles {
            taper(m, at, 0.031, h, seed.wrapping_add(i as u32), true);
        }
    }
}
