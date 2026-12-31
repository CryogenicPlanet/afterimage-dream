use crate::{blood, model::*};

const STONE: Finish = surface("stone", 0x84726f, 42, 10);
const SLATE: Finish = surface("stone", 0x27434b, 33, 18);
const WET: Finish = surface("stone", 0x11222d, 23, 21);
const POOL: Finish = surface("pool", 0x285466, 10, 38);
const FLOW: Finish = surface("flow", 0x8bcbda, 11, 32).alpha(60);
const FOAM: Finish = surface("foam", 0xd5fcff, 31, 5).alpha(69).lit(3);

fn splash(m: &mut Model, rng: &mut Random, c: V, size: f32, count: usize) {
    // y on the texture clock is a stable spray phase. Each fleck travels
    // as one body. Its width tapers to avoid the hard square particle edge.
    for _ in 0..count {
        let angle = rng.span(0., TAU);
        let d = radial(angle);
        let phase = rng.unit();
        let r = rng.span(0.002, 0.011);
        let diameter = rng.span(0.15, 0.94) * size;
        if m.distant && phase > 0.23 {
            continue;
        }
        let start = c + d * diameter + V::Y * (r * 1.37);
        let side = d.cross(V::Y);
        m.mapped(FOAM, 4, 2, true, |u, t| {
            let (s, cos) = (u * TAU).sin_cos();
            let profile = 1. - (2. * t - 1.).abs() * 0.97;
            let p = start + (d * cos + side * s) * profile * r + V::Y * (t * 2. - 1.) * r * 1.78;
            (p, [phase, size])
        });
    }
}
fn pearls(m: &mut Model, rng: &mut Random, path: impl Fn(f32) -> V, count: usize) {
    const BEAD: Finish = surface("bead", 0x82b6cc, 8, 12).alpha(72);
    for i in 0..count {
        let phase = rng.unit();
        let t = (i as f32 + phase) / count as f32;
        let center =
            path(t) + (radial(phase * TAU) + V::Y * rng.span(-1., 1.)) * t * rng.span(0.01, 0.125);
        let r = rng.span(0.006, 0.031) * (1.1 - 0.52 * t);
        if m.distant && r < 0.014 {
            continue;
        }
        m.mapped(BEAD, 7, 5, true, |s, u| {
            let (a, b) = (PI * (u - 0.5)).sin_cos();
            (center + (radial(TAU * s) * b + V::Y * a) * r, [phase, t])
        });
    }
}
#[allow(clippy::too_many_arguments)]
fn spout(
    m: &mut Model,
    start: V,
    radial_dir: V,
    reach: f32,
    rise: f32,
    level: f32,
    thick: f32,
    phase: f32,
    g: f32,
) -> V {
    let gravity = g * 9.81;
    let up = (2. * 9.81 * rise).sqrt();
    let flight = |acc: f32| (up + (up * up + 2. * acc * (start.y - level)).sqrt()) / acc;
    let time = flight(gravity.max(0.001)).min(4.);
    let reach = reach * time / flight(9.81);
    let origin =
        |t: f32| start + radial_dir * t * reach + V::Y * (up - 0.5 * gravity * t * time) * time * t;
    let side = radial_dir.cross(V::Y);
    m.mapped(FLOW, 6, 32, true, |s, t| {
        let w = thick * (1. - t * 0.56) * (0.88 + 0.12 * (t * 35. + phase).cos());
        let slope = radial_dir * reach + V::Y * (up - gravity * time * t) * time;
        let binormal = slope.normalize_or_zero().cross(side);
        let (sn, cs) = (s * TAU).sin_cos();
        (
            origin(t) + (side * sn + binormal * cs) * w,
            [s + phase, t * time],
        )
    });
    origin(1.)
}
#[allow(clippy::too_many_arguments)]
fn spill(
    m: &mut Model,
    rng: &mut Random,
    start: V,
    forward: V,
    width: f32,
    height: f32,
    speed: f32,
    gravity: f32,
    steps: usize,
) -> V {
    let track = blood::fall(height, speed, gravity, steps);
    let side = V::Y.cross(forward);
    let phase = rng.span(1., 50.);
    m.mapped(FLOW, 4, steps - 1, false, |u, t| {
        let [z, y, travel] = track[(t * (steps - 1) as f32).round() as usize];
        let w = width * ((1. - 0.28 * t) + 0.18 * (t * 13. + phase).sin() * t);
        let arch = 0.003 * (u * 3. + t * 9.5 + phase).sin() + 0.009 * t * (t * 31. + phase).sin();
        (
            start + forward * (z + arch) - V::Y * y
                + side * ((u - 0.5) * w + 0.009 * t * (phase + t * 18.).cos()),
            [u + phase, travel],
        )
    });
    let [z, y, _] = *track.last().unwrap();
    start + forward * z - V::Y * y
}
pub(crate) fn cascade(m: &mut Model, seed: u32, f: Form, gravity: f32) {
    let mut rng = Random::new(seed);
    let h = f.height;
    let w = f.width;
    let d = f.depth;
    let pool = 0.26;
    m.solid(v(0., 0.15, 0.), v(w, 0.3, d));
    m.solid(v(0., h * 0.5, -0.548), v(w - 0.18, h, 0.36));
    m.block(SLATE, v(0., 0.101, 0.), v(w, 0.202, d), 0.037);
    m.block(WET, v(0., 0.204, 0.), v(w - 0.08, 0.035, d - 0.036), 0.008);
    for s in [-1., 1.] {
        for (x, z, dx, dz) in [
            (s * (w * 0.5 - 0.063), 0., 0.126, d),
            (0., s * (d * 0.5 - 0.063), w - 0.254, 0.126),
        ] {
            m.block(SLATE, v(x, 0.243, z), v(dx, 0.166, dz), 0.012);
            m.block(
                GOLD,
                v(x, 0.208, z),
                v(dx + 0.007, 0.017, dz + 0.007),
                0.003,
            );
            m.block(
                STONE,
                v(x, 0.31, z),
                v(dx + 0.018, 0.046, dz + 0.018),
                0.011,
            );
        }
        let x = s * (w * 0.5 - 0.205);
        m.block(SLATE, v(x, h * 0.5, -0.492), v(0.218, h, 0.401), 0.019);
        for i in -2..=2 {
            m.rod(
                if i != 0 { BRONZE } else { GOLD },
                v(x + i as f32 * 0.035, 0.292, -0.286),
                v(x + i as f32 * 0.035, h - 0.101, -0.286),
                0.012,
                0.012,
                9,
            );
        }
        for y in [0.41, h - 0.27, h - 0.22] {
            m.block(BRONZE, v(x, y, -0.49), v(0.272, 0.05, 0.417), 0.007);
        }
    }
    let wide = w - 0.63;
    m.block(WET, v(0., h * 0.5, -0.59), v(wide, h - 0.012, 0.214), 0.006);
    for j in 0..18 {
        let y = 0.34 + j as f32 * 0.128;
        let count = if j % 2 == 0 { 6 } else { 5 };
        for i in 0..count {
            let dx = wide / count as f32;
            let x = -wide * 0.5 + (i as f32 + 0.5) * dx;
            m.block(
                if rng.unit() > 0.26 { SLATE } else { WET },
                v(x, y, -0.461),
                v(dx - 0.004, 0.125, rng.span(0.083, 0.152)),
                0.004,
            );
        }
    }
    for (y, dx, dz, dy, s) in [
        (h - 0.041, w - 0.085, 0.55, 0.082, SLATE),
        (h - 0.094, w - 0.14, 0.51, 0.025, GOLD),
        (h - 0.152, w - 0.2, 0.47, 0.094, SLATE),
        (h - 0.233, wide, 0.511, 0.047, BRONZE),
        (h - 0.218, wide - 0.09, 0.517, 0.01, LIGHT),
    ] {
        m.block(s, v(0., y, -0.446), v(dx, dy, dz), 0.007);
    }
    let high = h - 0.211;
    let width = wide - 0.18;
    // Thin continuous backing sheet of falling water behind the braided streams
    // so the curtain reads as one living veil rather than gapped vertical ribbons.
    if gravity >= 0.06 {
        let track = blood::fall(high - pool, 0.42, gravity, 18);
        m.mapped(FLOW, 12, 17, false, |u, t| {
            let [z_f, y_f, travel] = track[(t * 17.).round() as usize];
            let x = (u - 0.5) * width;
            let ripple = 0.008 * (u * 29. + t * 14.).sin() * t;
            (v(x, high - y_f, -0.218 + z_f + ripple), [u * 7.5, travel])
        });
    }
    let mut z = 0.;
    for i in 0..f.repeat {
        let step = width / f.repeat as f32;
        let start = v(-width * 0.5 + step * (i as f32 + 0.5), high, -0.198);
        let speed = rng.span(0.39, 0.54);
        if gravity < 0.06 {
            pearls(
                m,
                &mut rng,
                |t| start + V::Z * (speed * 3. * t) - V::Y * (4.905 * gravity * 9. * t * t),
                27,
            );
            z += d;
            continue;
        }
        let p = spill(
            m,
            &mut rng,
            start,
            V::Z,
            step * 1.31,
            if speed * (2. * (high - pool) / (gravity * 9.81)).sqrt() + start.z > d * 0.5 - 0.118 {
                high - 0.01
            } else {
                high - pool
            },
            speed,
            gravity,
            25,
        );
        z += p.z;
        splash(m, &mut rng, p, 0.135, 19);
    }
    z /= f.repeat as f32;
    m.mapped(POOL, 94, 54, false, |u, t| {
        let x = (u - 0.5) * (w - 0.238);
        let pos = (0.5 - t) * (d - 0.242);
        let dist = (pos - z).abs();
        (
            v(
                x,
                pool + (x * 31.).sin() * (pos * 43.).sin() * 0.007 * (-8. * dist).exp(),
                pos,
            ),
            [x, dist],
        )
    });
}

fn bowl(m: &mut Model, c: V, r: f32, y: f32) {
    let profile = [
        (0.0, -0.261),
        (0.135, -0.26),
        (0.24, -0.237),
        (0.46, -0.204),
        (0.66, -0.149),
        (0.859, -0.102),
        (0.966, -0.054),
        (1., -0.018),
        (1., -0.009),
        (0.93, -0.008),
        (0.84, -0.096),
        (0.43, -0.161),
        (0., -0.172),
    ];
    m.grid(STONE, 128, profile.len() - 1, true, |u, t| {
        let a = u * TAU;
        let (size, h) = profile[(t * (profile.len() - 1) as f32).round() as usize];
        let flute = 1. + 0.015 * (a * 32.).cos();
        c + radial(a) * (size * r * flute) + V::Y * (y + h)
    });
    m.ring(GOLD, c + V::Y * (y - 0.037), r * 0.985, 0.017, 76);
    m.ring(BRONZE, c + V::Y * (y - 0.128), r * 0.758, 0.016, 64);
}
pub(crate) fn fountain(m: &mut Model, seed: u32, f: Form, gravity: f32) {
    let mut rng = Random::new(seed);
    let radius = f.width * 0.5;
    m.solid(V::Y * 0.166, v(f.width, 0.332, f.depth));
    m.solid(V::Y * 0.66, v(1.42, 1.12, 1.42));
    m.solid(V::Y * 1.296, v(0.78, 0.84, 0.78));
    m.turn(
        SLATE,
        V::ZERO,
        88,
        &[
            (0., 0.),
            (1.102, 0.),
            (1.126, 0.017),
            (1.13, 0.045),
            (1.077, 0.085),
            (1.063, 0.11),
            (1.125, 0.213),
            (1.136, 0.241),
            (1.171, 0.28),
            (1.18, 0.316),
            (1.16, 0.333),
            (1.074, 0.339),
            (1.047, 0.296),
            (0.979, 0.145),
            (0., 0.145),
        ],
    );
    for (y, r) in [(0.033, 1.123), (0.253, 1.148), (0.323, 1.165)] {
        m.ring(GOLD, V::Y * y, r, 0.012, 84);
    }
    m.turn(
        STONE,
        V::ZERO,
        48,
        &[
            (0., 0.174),
            (0.333, 0.254),
            (0.327, 0.35),
            (0.249, 0.398),
            (0.18, 0.482),
            (0.16, 0.684),
            (0.22, 0.819),
            (0.18, 0.956),
            (0.165, 1.02),
            (0.118, 1.095),
            (0.087, 1.262),
            (0.089, 1.40),
            (0.113, 1.513),
            (0.081, 1.68),
            (0.086, 1.761),
            (0., 1.774),
        ],
    );
    for (y, r) in [
        (0.38, 0.29),
        (0.47, 0.188),
        (0.73, 0.185),
        (1.05, 0.148),
        (1.34, 0.096),
        (1.74, 0.088),
    ] {
        m.ring(GOLD, V::Y * y, r, 0.012, 36);
    }
    let tiers = [(radius - 0.116, 0.288), (0.704, 0.971), (0.373, 1.57)];
    let mut impacts = [0.85, 0.529, 0.234];
    for i in 1..3 {
        let (r, y) = tiers[i];
        let (r0, _) = tiers[i - 1];
        bowl(m, V::ZERO, r, y);
        let n = if i == 1 { f.repeat } else { 7 };
        let mut sum = 0.;
        for j in 0..n {
            let a = TAU * j as f32 / n as f32 + 0.35 * i as f32;
            for k in -2..=2 {
                let d = radial(a + k as f32 * 0.022 / r);
                let u = rng.span(0.292, 0.440);
                if gravity < 0.06 {
                    let base = d * (r - 0.012) + V::Y * y;
                    pearls(
                        m,
                        &mut rng,
                        |t| base + d * (u * 2. * t) - V::Y * (19.62 * gravity * t * t),
                        14,
                    );
                    sum += r0 + 1.;
                    continue;
                }
                // A shallower arc can clear the next tier. Continue until
                // a lower basin or the paving actually intercepts the jet.
                let hit = (0..i)
                    .rev()
                    .map(|k| tiers[k])
                    .find_map(|(radius, level)| {
                        let reach = (2. * (y - level) / (gravity * 9.81)).sqrt() * u + r - 0.012;
                        (reach < radius - 0.015).then_some(level)
                    })
                    .unwrap_or(0.01);
                let p = spill(
                    m,
                    &mut rng,
                    d * (r - 0.012) + V::Y * y,
                    d,
                    0.025,
                    y - hit,
                    u,
                    gravity,
                    17,
                );
                sum += p.x.hypot(p.z);
                splash(m, &mut rng, p, 0.091, 9);
            }
        }
        impacts[i - 1] = sum / (n * 5) as f32;
    }
    for i in 0..3 {
        let (r, y) = tiers[i];
        let impact = impacts[i];
        m.mapped(POOL, 85, 30, true, |u, t| {
            let d = radial(u * TAU);
            let x = r * (1. - t);
            let delta = (x - impact).abs();
            (
                d * x + V::Y * (y + 0.005 * (-9. * delta).exp() * (64. * x).sin()),
                [u * r * TAU, delta],
            )
        });
    }
    for j in 0..13 {
        let d = radial(j as f32 * 2.39996);
        let high = rng.span(0.29, 0.59);
        if gravity < 0.16 {
            pearls(
                m,
                &mut rng,
                |t| {
                    d * (0.029 + 0.5 * t)
                        + V::Y * (1.768 + (19.62 * high).sqrt() * t - 4.905 * gravity * t * t)
                },
                36,
            );
            continue;
        }
        let p = spout(
            m,
            d * 0.029 + V::Y * 1.768,
            d,
            rng.span(0.10, 0.261),
            high,
            1.57,
            0.016,
            j as f32,
            gravity,
        );
        splash(m, &mut rng, p, 0.061, 12);
    }
    for j in 0..f.repeat {
        let d = radial(TAU * (j as f32 + 0.5) / f.repeat as f32 + 0.35);
        let p = d * 0.924 + V::Y * 0.315;
        m.oval(GOLD, p, v(0.032, 0.061, 0.032), 9);
        if gravity < 0.16 {
            pearls(
                m,
                &mut rng,
                |t| p + d * (0.59 * t) + V::Y * (2.95 * t - 4.905 * gravity * t * t),
                28,
            );
            continue;
        }
        let hit = spout(m, p, -d, 0.435, 0.44, 0.288, 0.011, j as f32, gravity);
        splash(m, &mut rng, hit, 0.076, 16);
    }
}
