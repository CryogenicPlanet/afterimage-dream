use crate::{blood, model::*};

const WAX: Finish = surface("wax", 0xf6e3c0, 46, 0);
const POOL: Finish = surface("wax", 0xf3d9a8, 13, 0);
const WICK: Finish = surface("char", 0x1d1512, 90, 1);
const EMBER: Finish = surface("filament", 0xff5a1e, 60, 0).lit(16);
const FIRE: Finish = surface("flame", 0xff8e23, 38, 0).lit(32).alpha(72);

/// A burning wax candle. V runs from the foot (0) to the lip (1), where the
/// flame shines through the wall. An emission on wax marks a lit candle.
pub(crate) fn taper(m: &mut Model, p: V, r: f32, h: f32, seed: u32, fire: bool) {
    let mut rng = Random::new(seed);
    let phase = seed as f32 * 0.73;
    let [wax, pool] = [WAX, POOL].map(|f| if fire { f.lit(1) } else { f });
    let q = p + V::Y * h;
    // Wax spills over the lowest parts of the lip and runs from there.
    let runs: [(f32, f32, f32); 6] = std::array::from_fn(|i| {
        let a = phase + i as f32 * 1.05 + rng.span(-0.3, 0.3);
        let long = [0.86, 0.3, 0.55, 0.16, 0.42, 0.22][i] * rng.span(0.75, 1.1);
        (a, long, rng.span(0.8, 1.25))
    });
    let lip = |a: f32| {
        let dips: f32 = runs
            .iter()
            .map(|&(b, long, _)| (0.05 + 0.1 * long) * (6. * ((a - b).cos() - 1.)).exp())
            .sum();
        0.05 * (a * 2. + phase).sin() + 0.03 * (5. * a - 0.6).sin() - dips
    };
    let wall = [
        (0., 0., 0.),
        (0.96, 0., 0.),
        (1., 0.008, 0.),
        (0.995, 0.25, 0.),
        (0.985, 0.55, 0.),
        (0.975, 0.84, 0.2),
        (0.98, 0.95, 0.7),
        (0.965, 0.992, 1.),
        (0.93, 1.002, 1.),
        (0.885, 0.992, 1.),
        (0.845, 0.962, 0.6),
        (0.80, 0.93, 0.),
    ];
    let last = wall.len() - 1;
    let sides = if m.distant { 20 } else { 40 };
    m.mapped(wax, sides, last, true, |u, t| {
        let (w, y, melt) = wall[(t * last as f32).round() as usize];
        let a = TAU * u;
        let sag = 1. + 0.012 * (3. * a + 9. * y).sin();
        let at = radial(a) * (r * w * sag) + V::Y * (h * y + melt * lip(a) * r);
        (p + at, [u, y])
    });
    // Liquid wax meets the wall and the wick a little higher.
    let rings = if m.distant { 2 } else { 7 };
    m.mapped(pool, sides, rings, true, |u, t| {
        let d = 0.86 * (1. - t);
        let climb = 0.03 * (-d * 9.).exp() + 0.035 * ((d - 0.86) * 14.).exp();
        (
            q + radial(TAU * u) * (r * d) + V::Y * (climb * r - 0.052 * h),
            [u, 1.],
        )
    });
    for &(a, long, wide) in &runs[..if m.distant { 2 } else { 6 }] {
        let start = h * 0.985 + lip(a) * r;
        let (sides, rows) = if m.distant { (6, 5) } else { (10, 16) };
        m.mapped(wax, sides, rows, true, |u, t| {
            let (s, c) = (u * TAU).sin_cos();
            // A thin stream that swells into the bead where it froze.
            let bead = ((t - 0.86) / 0.14).clamp(-1., 1.);
            let swell = 0.075 * (1. - bead * bead).max(0.).sqrt();
            let end = if t > 0.86 {
                (1. - bead * bead).max(0.).sqrt()
            } else {
                1.
            };
            let stream = 0.06 + 0.085 * (-14. * t).exp() + 0.014 * (t * 13. + a).sin();
            let half = (stream * end + swell) * wide * r;
            let y = start - t * long * h;
            let path = a + 0.07 * (t * 5. + phase).sin() * t;
            let out = radial(path);
            let at = out * (r * 0.972 + c.max(-0.2) * half * 0.72) + V::Y.cross(out) * (s * half);
            (p + at + V::Y * y, [u, y / h])
        });
    }
    if !fire {
        return;
    }
    // The wick leans out of the hottest part of the flame and glows there.
    let wick = |t: f32| q + v(0.16 * t * t, 0.5 * t - 0.05, 0.05 * t * t) * r;
    m.tube(WICK, 6, 5, |t| {
        (
            wick(t) - V::Y * (0.04 * h * (1. - t)),
            r * (0.05 - 0.008 * t),
        )
    });
    m.oval(EMBER, wick(1.), V::splat(r * 0.045), 6);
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
