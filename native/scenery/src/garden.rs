use crate::{blood, model::*};
const BARK: Finish = surface("bark", 0x593931, 88, 1);
const PLANTER: Finish = surface("stone", 0x45605e, 37, 21);
const SOIL: Finish = surface("soil", 0x271b23, 97, 0);
const STRING: Finish = surface("aged bronze", 0x644532, 42, 46);

/// The size of pieces that have only one.
pub(crate) fn form(kind: &str) -> Option<Form> {
    use crate::ironwork::{PANEL, RAIL};
    let (width, height, depth) = match kind {
        "railing" => (PANEL, RAIL, 0.11),
        "lantern" => (0.18, 0.353, 0.18),
        "pergola" => (6.3, 5.1, 5.5),
        "tulle" => (0.76, 0.12, 1.2),
        "envelope" => (0.42, 0.02, 0.272),
        _ => return None,
    };
    Some(Form {
        width,
        height,
        depth,
        solid_height: height,
        variation: 0.,
        repeat: 0,
    })
}

fn urn(m: &mut Model, rng: &mut Random) {
    m.turn(
        PLANTER,
        V::ZERO,
        54,
        &[
            (0., 0.),
            (0.46, 0.),
            (0.478, 0.017),
            (0.479, 0.035),
            (0.45, 0.069),
            (0.462, 0.09),
            (0.503, 0.102),
            (0.552, 0.158),
            (0.583, 0.268),
            (0.579, 0.327),
            (0.559, 0.34),
            (0.559, 0.37),
            (0.62, 0.381),
            (0.62, 0.415),
            (0.609, 0.434),
            (0.562, 0.437),
            (0.532, 0.407),
            (0.526, 0.349),
            (0., 0.349),
        ],
    );
    for (r, y) in [
        (0.475, 0.036),
        (0.464, 0.092),
        (0.579, 0.314),
        (0.617, 0.396),
    ] {
        m.ring(GOLD, V::Y * y, r, 0.007, 54);
    }
    for j in 0..36 {
        let d = radial(TAU * j as f32 / 36.);
        m.arc(
            BRONZE,
            [
                d * 0.469 + V::Y * 0.073,
                d * 0.495 + V::Y * 0.12,
                d * 0.612 + V::Y * 0.126,
                d * 0.575 + V::Y * 0.303,
            ],
            0.008,
            0.013,
            6,
        );
    }
    m.disc(SOIL, V::Y * 0.37, 0.54, 0.024, 54);
    for i in 0..135 {
        let a = 2.39996 * i as f32;
        let p = radial(a) * rng.span(0.175, 0.52) + V::Y * 0.378;
        let s = rng.span(0.011, 0.073);
        m.oval(
            if i % 3 == 0 {
                surface("stone", 0x857466, 85, 0)
            } else {
                surface("moss", 0x53603b, 92, 0)
            },
            p,
            v(1., 0.58, 1.) * s,
            6,
        );
        for j in 0..3 {
            let forward = radial(a + j as f32 * 1.24);
            let side = V::Y.cross(forward);
            let h = rng.span(0.034, 0.187);
            m.grid(surface("leaf", 0x587748, 59, 0), 1, 3, false, |u, t| {
                p + forward * h * t * t
                    + V::Y * h * (1.86 * t - 1.37 * t * t)
                    + side * (u - 0.5) * (0.024 - 0.023 * t)
            });
        }
    }
}

fn twig(m: &mut Model, rng: &mut Random, curve: [V; 4], r: f32, end: f32, n: usize) {
    let steps = if n > 8 { 13 } else { 7 };
    let rough = rng.span(0., TAU);
    m.tube(BARK, n, steps, |t| {
        (
            bezier(curve, t),
            mix(r, end, t) * (1. + 0.073 * (t * 17. + rough).sin()),
        )
    });
}

fn spray(m: &mut Model, rng: &mut Random, tip: V, axis: V, colors: &[Finish], lit: bool) {
    let length = rng.span(0.22, 0.48);
    let fwd = (axis
        + v(
            rng.span(-0.41, 0.41),
            rng.span(-0.44, 0.16),
            rng.span(-0.41, 0.41),
        ))
    .normalize_or_zero();
    let sweep = rng.span(0.22, 0.93);
    let stem = |t: f32| tip + length * (fwd * t - V::Y * t * t * sweep);
    m.tube(BARK, 4, 4, |t| (stem(t), 0.0058 - 0.0047 * t));
    let c = rng.unit();
    for j in 0..11 {
        let start = stem(0.04 + j as f32 * 0.094);
        let angle = j as f32 * 2.4 + c * TAU;
        let direction = radial(angle);
        let mid = direction.cross(V::Y);
        let length = rng.span(0.083, 0.178);
        let width = length * rng.span(0.23, 0.36);
        let rise = rng.span(-0.22, 0.7);
        let lean = rng.span(0.23, 1.);
        let twist = rng.span(-0.7, 0.68);
        let shade = ((rng.unit() * colors.len() as f32) as usize).min(colors.len() - 1);
        if m.distant {
            if j % 2 == 0 {
                m.grid(colors[shade], 1, 1, false, |u, t| {
                    start
                        + direction * (length * 1.13 * t)
                        + mid * ((u - 0.5) * width * 2.54)
                        + V::Y * (length * t * (rise - lean * 0.76))
                });
            }
            continue;
        }
        m.grid(colors[shade], 2, 4, false, |u, t| {
            let h = u * 2. - 1.;
            let edge = 1. - (t * 2. - 1.).powi(2);
            let offset = width * (0.042 + 0.958 * edge * (1.4 - 0.75 * t));
            start
                + direction * (length * t)
                + mid * (offset * h)
                + V::Y * (length * t * (rise - lean * t) + offset * (0.24 * h * h + h * twist))
        });
    }
    if lit && m.distant {
        m.oval(
            surface("petal", 0xe6a398, 55, 0),
            stem(0.69),
            V::splat(0.058),
            5,
        );
    } else if lit {
        let col = surface(
            "petal",
            if c < 0.28 {
                0xfff0d5
            } else if c < 0.6 {
                0xffc9cb
            } else {
                0xe58490
            },
            58,
            0,
        );
        for j in 0..3 {
            let o = stem(0.36 + 0.3 * j as f32);
            let r = rng.span(0.03, 0.054);
            for k in 0..5 {
                let d = radial(k as f32 * TAU / 5. + j as f32);
                let side = d.cross(V::Y);
                m.grid(col, 2, 2, false, |u, t| {
                    let s = u * 2. - 1.;
                    o + r
                        * (d * (t - 0.24 * s * s)
                            + side * s * (0.14 + t * 0.5)
                            + V::Y * (0.62 * t * t + 0.13 * s * s))
                });
            }
            m.oval(PIPING_FLORAL, o + V::Y * r * 0.38, V::splat(r * 0.21), 5);
        }
    }
}
const PIPING_FLORAL: Finish = surface("pollen", 0xffb557, 47, 8);

pub(crate) fn tree(m: &mut Model, seed: u32, f: Form) {
    let mut rng = Random::new(seed);
    let hues = match seed % 5 {
        0 => [0x433421, 0x994631, 0xcd6633, 0xae2d2b, 0xcb7837, 0xef9a4a],
        1 | 2 => [0x16352f, 0x284328, 0x466942, 0x658557, 0x3c604b, 0x719063],
        _ => [0x133737, 0x1e493d, 0x416437, 0x33684e, 0x598046, 0x82a158],
    };
    let colors = hues.map(|rgb| surface("leaf", rgb, 57, 0));
    let blossom = !seed.is_multiple_of(5);
    m.solid(V::Y * 0.225, v(f.width, 0.45, f.depth));
    m.solid(V::Y * 1.46, v(0.46, 2.24, 0.46));
    urn(m, &mut rng);
    let lean = radial(f.variation * TAU);
    let trunk = |y: f32| {
        let t = y / f.height;
        V::Y * y
            + lean * (0.31 * t * (1. + 0.46 * (8. * t + 1.7).sin()))
            + V::Z * 0.062 * (t * 12.).sin()
    };
    for j in 0..9 {
        let axis = radial(j as f32 * TAU / 9. + f.variation);
        twig(
            m,
            &mut rng,
            [
                trunk(0.77),
                trunk(0.48),
                axis * 0.275 + V::Y * 0.4,
                axis * 0.5 + V::Y * 0.365,
            ],
            0.111,
            0.011,
            10,
        );
    }
    m.grid(BARK, 29, 37, true, |s, t| {
        let y = 0.357 + (f.height * 0.725 - 0.357) * t;
        let r =
            mix(0.142, 0.021, t) + 0.091 * (-24. * t).exp() + 0.005 * (9. * s * TAU + 4. * t).sin();
        trunk(y) + radial(s * TAU + 0.7 * t) * r
    });
    let branches = blood::boughs(&f, seed);
    for (j, b) in branches.iter().enumerate() {
        let ray = radial(b.azimuth);
        let side = V::Y.cross(ray);
        let root = trunk(b.base);
        let tip = root + ray * b.reach + V::Y * b.rise + side * b.bend;
        let limb = [
            root,
            root + ray * b.reach * 0.42 + V::Y * 0.45,
            tip - ray * 0.46 + side * (b.bend * 0.48) - V::Y * 0.12,
            tip,
        ];
        twig(m, &mut rng, limb, 0.082 - j as f32 * 0.0036, 0.011, 11);
        for k in 0..6 {
            let t = 0.21 + 0.155 * k as f32;
            let start = bezier(limb, t);
            let forward =
                radial(b.azimuth + rng.span(0.43, 1.42) * if k % 2 == 0 { 1. } else { -1. });
            let end = start + forward * rng.span(0.27, 0.67) + V::Y * rng.span(0.09, 0.51);
            let sub = [
                start,
                start + V::Y * 0.155 + forward * 0.106,
                end - forward * 0.186,
                end,
            ];
            twig(m, &mut rng, sub, 0.025 - 0.012 * t, 0.006, 6);
            for j in 0..7 {
                let a = rng.span(-1.25, 1.25);
                let aim = Quat::from_rotation_y(a) * forward + V::Y * rng.span(-0.18, 0.66);
                let flowers = blossom && rng.unit() < 0.46;
                spray(
                    m,
                    &mut rng,
                    bezier(sub, 0.15 + 0.136 * j as f32),
                    aim,
                    &colors,
                    flowers,
                );
            }
        }
        // Pearl lights hung from real points on each main branch.
        if j < 9 {
            let a = bezier(limb, 0.34);
            let b = bezier(limb, 0.96);
            let garland = |t: f32| a.lerp(b, t) - V::Y * (0.32 * 4. * t * (1. - t));
            m.tube(STRING, 4, 12, |t| (garland(t), 0.0026));
            for k in 1..=8 {
                let q = garland(k as f32 / 9.);
                let h = rng.span(0.026, 0.16);
                m.rod(STRING, q, q - V::Y * h, 0.002, 0.002, 4);
                m.oval(LIGHT, q - V::Y * h, v(0.011, 0.023, 0.011), 7);
            }
        }
    }
}
