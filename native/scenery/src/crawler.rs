//! The hotel's armoured projection carriage. +Z is the lens end.
use crate::model::*;

const RUBBER: Finish = surface("tyre", 0x1b1c22, 76, 4);
const IRON: Finish = surface("steel", 0x464755, 41, 65);
const RIM: Finish = surface("steel", 0xa59f96, 26, 79);
const REAR: Finish = surface("headlamp", 0xff3938, 21, 12).lit(22);
const DECK: f32 = 1.84;
const BELT: f32 = 0.68;
const AXLE: f32 = 0.435;

pub(crate) fn form(seed: u32) -> Form {
    Form {
        width: 3.2,
        height: 2.76,
        depth: 6.4,
        solid_height: 2.76,
        variation: Random::new(seed).unit(),
        repeat: 7,
    }
}

// Armoured shells are lofts of rounded rectangles. The last column offsets
// each ring fore and aft, giving the glacis a different rake from the back.
fn shell(m: &mut Model, paint: Finish, rings: &[(f32, f32, f32, f32)]) {
    let last = rings.len() - 1;
    m.grid(paint, 48, last, true, |u, t| {
        let (y, x, z, offset) = rings[(t * last as f32).round() as usize];
        let (s, c) = (u * TAU).sin_cos();
        v(round(s, 0.48) * x, y, round(c, 0.48) * z + offset)
    });
}

// The inside, outside and edges of the belt share one rhomboid path. Orient
// each shoe to its own stretch of track, including the raised idlers.
fn track(m: &mut Model, x: f32, end: f32) {
    let path = [
        (0., -2.08),
        (0., 1.96),
        (0.07, 2.16),
        (0.79, 3.06),
        (0.99, end),
        (1.25, end),
        (1.50, 3.05),
        (1.65, 2.85),
        (1.70, 2.64),
        (1.70, -2.57),
        (1.61, -2.87),
        (1.30, -end),
        (0.97, -end),
        (0.72, -3.05),
        (0.08, -2.30),
        (0., -2.08),
    ]
    .map(|(y, z)| v(x, y, z));
    let n = path.len() - 1;
    let width = if m.distant { BELT } else { BELT - 0.05 };
    let inset = if m.distant { 0. } else { 0.042 };
    let rail = |t: f32, gap: f32| {
        let p = path[(t * n as f32).round() as usize];
        v(x, p.y + (0.85 - p.y) * gap / 0.85, p.z * (1. - gap / end))
    };
    m.grid(RUBBER, 1, n, false, |u, t| {
        rail(t, inset) + V::X * ((u - 0.5) * width)
    });
    m.grid(IRON, 1, n, false, |u, t| {
        rail(t, 0.145) + V::X * ((0.5 - u) * width)
    });
    for side in [-1., 1.] {
        m.grid(RUBBER, 1, n, false, |u, t| {
            let a = if side > 0. { u } else { 1. - u };
            rail(t, mix(inset, 0.145, a)) + V::X * (side * width * 0.5)
        });
        // Recessed backing plate behind the rollers.
        m.grid(IRON, 1, n, false, |u, t| {
            let a = if side > 0. { u } else { 1. - u };
            rail(t, 0.13).lerp(v(x, 0.85, 0.), a) + V::X * (side * 0.065)
        });
    }
    for pair in path.windows(2) {
        let delta = pair[1] - pair[0];
        let count = (delta.length() / 0.19).round().max(1.) as usize;
        let pitch = delta.length() / count as f32;
        let angle = Quat::from_rotation_x(-delta.y.atan2(delta.z));
        for i in 0..count {
            let p = pair[0] + delta * ((i as f32 + 0.5) / count as f32);
            if m.distant {
                // Keep the transverse rhythm at a distance with a single face.
                if p.y > 0. {
                    m.grid(IRON, 1, 1, false, |u, t| {
                        p + angle * v((u - 0.5) * 0.64, -0.0005, (t - 0.5) * pitch * 0.27)
                    });
                }
                continue;
            }
            m.apply(p, angle, |m| {
                m.block(IRON, V::Y * 0.065, v(BELT, 0.082, 0.92 * pitch), 0.);
                m.block(RUBBER, V::Y * 0.019, v(0.49, 0.038, 0.69 * pitch), 0.);
                m.block(
                    RIM,
                    v(x.signum() * 0.302, 0.021, 0.),
                    v(0.058, 0.024, 0.30 * pitch),
                    0.,
                );
            });
        }
    }
}

fn roller(m: &mut Model, paint: Finish, p: V, r: f32) {
    let facing = Quat::from_rotation_z(-p.x.signum() * HALF_PI);
    m.apply(p, facing, |m| {
        let at = |d: f32| V::Y * d;
        m.turn(
            RUBBER,
            V::ZERO,
            24,
            &[
                (0., -0.24),
                (r, -0.24),
                (r, 0.218),
                (r * 0.92, 0.24),
                (r * 0.80, 0.24),
            ],
        );
        m.turn(
            paint,
            V::ZERO,
            24,
            &[
                (r * 0.81, 0.24),
                (r * 0.68, 0.25),
                (r * 0.56, 0.21),
                (0., 0.21),
            ],
        );
        m.turn(
            GOLD,
            V::ZERO,
            16,
            &[
                (r * 0.31, 0.205),
                (r * 0.26, 0.283),
                (r * 0.16, 0.303),
                (0., 0.305),
            ],
        );
        if m.distant {
            return;
        }
        m.ring(RIM, at(0.24), r * 0.80, 0.014, 24);
        m.ring(BRONZE, at(0.235), r * 0.62, 0.012, 20);
        for i in 0..8 {
            let dir = radial(TAU * i as f32 / 8.);
            let a = at(0.226) + dir * (0.30 * r);
            let b = at(0.239) + dir * (0.67 * r);
            m.rod(BRONZE, a, b, 0.027, 0.016, 6);
        }
        m.disc(IRON, at(0.305), 0.035, 0.022, 6);
    });
}

fn flank(m: &mut Model, paint: Finish, x: f32, f: Form) {
    track(m, x, f.depth * 0.5);
    let s = x.signum();
    for i in 0..f.repeat {
        let z = (i as f32 - (f.repeat - 1) as f32 * 0.5) * 0.612;
        roller(m, paint, v(x, AXLE, z), AXLE - 0.145);
    }
    for end in [-1., 1.] {
        roller(m, paint, v(x, 1.092, end * 2.59), 0.455);
    }
    // Sponson with gilt moulding, winged medallion and a row of rivets.
    m.apply(v(x, 1.125, 0.), Quat::from_rotation_z(-s * HALF_PI), |m| {
        shell(
            m,
            paint,
            &[
                (0., 0.41, 2.01, 0.),
                (0.20, 0.41, 2.09, 0.),
                (0.271, 0.36, 2.03, 0.),
                (0.287, 0.30, 1.93, 0.),
                (0.287, 0., 0., 0.),
            ],
        );
        shell(
            m,
            GOLD,
            &[(0.23, 0.395, 2.08, 0.), (0.258, 0.378, 2.06, 0.)],
        );
        for j in -1_i32..=1 {
            m.block(
                GOLD,
                v(s * 0.082 * j as f32, 0.29, 0.),
                v(0.031, 0.02, 3.65 - 0.52 * (j + 1) as f32),
                0.,
            );
        }
        m.disc(BRONZE, V::Y * 0.296, 0.262, 0.058, 32);
        m.disc(INK, V::Y * 0.325, 0.213, 0.016, 28);
        m.apply(V::Y * 0.333, Quat::from_rotation_y(PI * 0.25), |m| {
            m.block(GOLD, V::ZERO, v(0.227, 0.014, 0.227), 0.);
        });
        if !m.distant {
            for j in -7..=7 {
                for d in [-1., 1.] {
                    m.oval(
                        RIM,
                        v(d * 0.273, 0.287, 0.236 * j as f32),
                        V::splat(0.021),
                        6,
                    );
                }
            }
        }
    });
}

fn hull(m: &mut Model, paint: Finish, light: Finish) {
    shell(
        m,
        paint,
        &[
            (0.40, 0., 0., 0.),
            (0.40, 0.84, 2.15, 0.),
            (0.50, 0.94, 2.34, 0.),
            (0.91, 1.00, 2.79, 0.01),
            (1.03, 1.03, 2.83, 0.01),
            (1.38, 1.03, 2.83, 0.01),
            (1.48, 1.04, 2.78, 0.),
            (1.75, 1.06, 2.39, -0.18),
            (1.80, 1.02, 2.26, -0.20),
            (DECK, 0.92, 2.17, -0.2),
            (DECK, 0., 0., -0.2),
        ],
    );
    shell(
        m,
        BRONZE,
        &[(0.94, 1.02, 2.823, 0.01), (1.01, 1.044, 2.839, 0.01)],
    );
    for s in [-1., 1.] {
        let nose = v(0.526 * s, 1.215, 2.786);
        m.block(BRONZE, nose, v(0.624, 0.292, 0.17), 0.059);
        m.block(INK, nose + V::Z * 0.077, v(0.561, 0.209, 0.063), 0.021);
        m.block(LIGHT, nose + V::Z * 0.111, v(0.478, 0.082, 0.024), 0.01);
        let tail = v(0.57 * s, 1.26, -2.725);
        m.block(BRONZE, tail, v(0.420, 0.159, 0.248), 0.037);
        m.block(REAR, tail - V::Z * 0.126, v(0.356, 0.091, 0.043), 0.018);
        if !m.distant {
            // Gilt coach lines follow the slope of the bonnet.
            let x = 0.37 * s;
            let a = v(x, 1.465, 2.77);
            let b = v(x, 1.782, 2.14);
            m.rod(GOLD, a, b, 0.013, 0.023, 7);
            m.oval(BRONZE, a, V::splat(0.038), 10);
            m.oval(BRONZE, b, V::splat(0.038), 10);
        }
        // Paired stacks and louvres behind the turntable.
        let stack = v(0.644 * s, DECK - 0.04, -1.90);
        m.turn(
            IRON,
            stack,
            20,
            &[
                (0.18, 0.),
                (0.18, 0.14),
                (0.125, 0.19),
                (0.125, 0.42),
                (0.162, 0.45),
                (0.162, 0.51),
                (0.104, 0.51),
                (0.104, 0.18),
                (0., 0.18),
            ],
        );
        for y in [0.14, 0.38, 0.49] {
            m.ring(
                BRONZE,
                stack + V::Y * y,
                if y == 0.38 { 0.127 } else { 0.163 },
                0.018,
                16,
            );
        }
    }
    m.block(INK, v(0., DECK, -1.935), v(0.786, 0.098, 0.809), 0.041);
    for j in -3..=3 {
        m.block(
            IRON,
            v(0., DECK + 0.056, -1.935 + 0.103 * j as f32),
            v(0.711, 0.034, 0.056),
            0.,
        );
    }
    // Front and rear radiator shutters.
    for s in [-1., 1.] {
        let w = if s > 0. { 0.358 } else { 0.676 };
        let p = v(0., 1.193, s * 2.83);
        m.block(INK, p, v(w, 0.536, 0.109), 0.033);
        for j in -3..=3 {
            m.block(
                GOLD,
                p + v(w * 0.125 * j as f32, 0., 0.059 * s),
                v(0.024, 0.464, 0.032),
                0.,
            );
        }
    }
    m.block(IRON, v(0., 1.776, 1.811), v(1.199, 0.248, 0.439), 0.076);
    m.block(light, v(0., 1.803, 2.033), v(0.958, 0.046, 0.033), 0.);
}

fn projector(m: &mut Model, paint: Finish, light: Finish, f: Form) {
    let pivot = v(0., DECK, -0.16);
    m.disc(IRON, pivot, 1.022, 0.16, 40);
    m.ring(GOLD, pivot + V::Y * 0.059, 1.018, 0.023, 36);
    m.apply(pivot, Quat::IDENTITY, |m| {
        shell(
            m,
            paint,
            &[
                (0.06, 0.97, 1.10, 0.),
                (0.14, 1.025, 1.15, 0.),
                (0.21, 1.024, 1.145, 0.),
                (0.54, 0.903, 1.025, -0.051),
                (0.61, 0.829, 0.961, -0.08),
                (0.655, 0.729, 0.857, -0.10),
                (0.665, 0., 0., -0.10),
            ],
        );
        shell(
            m,
            BRONZE,
            &[(0.475, 0.956, 1.091, -0.043), (0.525, 0.936, 1.073, -0.044)],
        );
        shell(
            m,
            INK,
            &[(0.30, 1.012, 1.137, -0.012), (0.47, 0.951, 1.084, -0.036)],
        );
        shell(
            m,
            light,
            &[(0.35, 1.003, 1.128, -0.019), (0.414, 0.980, 1.108, -0.028)],
        );
        let windows = if f.variation < 0.5 { 8 } else { 12 };
        for i in 0..windows {
            let (s, c) = (TAU * i as f32 / windows as f32).sin_cos();
            let a = v(round(s, 0.48), 0., round(c, 0.48));
            m.rod(
                paint,
                a * v(1.021, 0., 1.146) + v(0., 0.234, 0.),
                a * v(0.928, 0., 1.056) + v(0., 0.518, -0.046),
                0.046,
                0.032,
                8,
            );
        }
    });
    let top = v(-0.253, f.height, -0.541);
    m.turn(
        paint,
        top,
        28,
        &[
            (0.408, -0.312),
            (0.395, -0.235),
            (0.347, -0.21),
            (0.328, -0.085),
            (0.287, -0.046),
            (0.152, 0.),
            (0., 0.),
        ],
    );
    m.ring(GOLD, top - V::Y * 0.089, 0.332, 0.017, 28);
    m.disc(LIGHT, top - V::Y * 0.147, 0.348, 0.052, 28);
    // A telescoping cinema lens and illuminated aperture at the leading end.
    m.apply(v(0., 2.21, 0.), Quat::from_rotation_x(HALF_PI), |m| {
        m.turn(
            paint,
            V::ZERO,
            24,
            &[
                (0.245, 0.74),
                (0.245, 0.99),
                (0.214, 1.17),
                (0.177, 1.22),
                (0.161, 1.44),
                (0.137, 1.52),
                (0.104, 2.78),
                (0.143, 2.83),
                (0.152, 3.11),
                (0.139, 3.16),
                (0.109, 3.16),
                (0.109, 3.04),
                (0., 3.04),
            ],
        );
        for (z, r) in [
            (1.01, 0.244),
            (1.22, 0.176),
            (1.445, 0.155),
            (2.81, 0.134),
            (3.125, 0.15),
        ] {
            m.ring(GOLD, V::Y * z, r, 0.016, 20);
        }
        m.oval(light, V::Y * 3.06, v(0.106, 0.032, 0.106), 16);
    });
}

pub(crate) fn tank(m: &mut Model, seed: u32, f: Form) {
    let (coat, lamp) = [
        (0x245c57, 0x6affec),
        (0x7a2c39, 0xffa856),
        (0x2e455f, 0x67d4ff),
    ][seed as usize % 3];
    let paint = surface("enamel", coat, 23, 47);
    let light = surface("headlamp", lamp, 14, 15).lit(25);
    for s in [-1., 1.] {
        let x = s * (f.width - BELT) * 0.5;
        flank(m, paint, x, f);
        m.solid(v(x, 0.85, 0.), v(BELT, 1.70, 5.20));
        m.solid(v(x, 0.99, 0.), v(BELT, 1.42, f.depth));
    }
    hull(m, paint, light);
    projector(m, paint, light, f);
    m.solid(v(0., 1.16, 0.), v(2.13, 1.52, 5.84));
    m.solid(v(0., 2.16, -0.16), v(2.15, 0.72, 2.40));
    m.solid(v(-0.253, f.height - 0.16, -0.541), v(0.82, 0.32, 0.82));
    m.solid(v(0., 2.21, 1.95), v(0.53, 0.53, 2.44));
    m.solid(v(0., 2.05, -1.90), v(1.66, 0.54, 0.38));
}

#[cfg(test)]
mod tests {
    use crate::{Detail, build, form, generate};
    use glam::Vec3;

    #[test]
    fn tracks_meet_the_ground_and_fittings_stay_inside_the_boxes() {
        for seed in [6, u32::MAX / 2] {
            let f = form("tank", seed).unwrap();
            let near = generate("tank", seed).unwrap();
            let far = build("tank", seed, 1., Detail::Far).unwrap();
            assert_eq!(near.boxes, far.boxes);
            assert!(far.triangles() < near.triangles() / 2);
            for asset in [near, far] {
                let mut lo = Vec3::splat(f32::INFINITY);
                let mut hi = -lo;
                let mut contact = [false; 2];
                for v in asset.parts.iter().flat_map(|p| &p.vertices) {
                    let p = Vec3::from(v.position);
                    lo = lo.min(p);
                    hi = hi.max(p);
                    if p.y.abs() < 0.001 {
                        assert!(p.x.abs() > 0.9);
                        contact[(p.x > 0.) as usize] = true;
                    }
                    assert!(
                        asset.boxes.iter().any(|&[x, y, z, w, h, d]| {
                            ((p - Vec3::new(x, y, z)).abs() - Vec3::new(w, h, d) * 0.5)
                                .max_element()
                                < 0.001
                        }),
                        "uncovered fitting at {p:?}"
                    );
                }
                assert_eq!(contact, [true; 2]);
                let span = Vec3::new(f.width, f.height, f.depth);
                assert!(lo.abs_diff_eq(span * Vec3::new(-0.5, 0., -0.5), 0.001));
                assert!(hi.abs_diff_eq(span * Vec3::new(0.5, 1., 0.5), 0.001));
                assert!(
                    asset.parts.iter().any(|part| part.emission > 0.
                        && part.vertices.iter().any(|v| v.position[2] > 3.))
                );
            }
        }
    }
}
