//! Terrace ironwork: forged railings, newel lanterns and a cast pergola.
use crate::model::*;

const IRON: Finish = surface("wrought", 0x26332d, 46, 32);
const GILDED: Finish = surface("aged bronze", 0x9a6f35, 41, 78);

/// Panels stand side by side on this pitch, each with the post at its -X end.
pub const PANEL: f32 = 0.8;
/// The top of the handrail, where a lantern stands.
pub const RAIL: f32 = 1.126;
/// Half the plan of the pergola between column centres, and its beam height.
const BAY: V = V::new(3., 4., 2.6);

/// A forged bar drawn through sampled points.
fn bar(m: &mut Model, finish: Finish, sides: usize, points: &[V], r: impl Fn(f32) -> f32) {
    let last = points.len() - 1;
    m.tube(finish, sides, last, |t| {
        (points[(t * last as f32).round() as usize], r(t))
    });
}

/// Half a scroll in the XY plane. It leaves `from` along `heading` and winds
/// up tighter toward its end, as a smith bends it round a jig.
fn scroll(from: V, heading: f32, length: f32, bend: [f32; 2], steps: usize) -> Vec<V> {
    let mut out = vec![from];
    let (mut p, mut a) = (from, heading);
    let ds = length / steps as f32;
    for i in 0..steps {
        let u = (i as f32 + 0.5) / steps as f32;
        a += (bend[0] + bend[1] * u * u * u) * ds;
        p += v(a.cos(), a.sin(), 0.) * ds;
        out.push(p);
    }
    out
}

/// A ring standing in the plane of `x` and Y.
fn hoop(m: &mut Model, finish: Finish, c: V, x: V, r: f32, tube: f32) {
    let z = x.cross(V::Y);
    let (w, h) = if m.distant { (14, 3) } else { (20, 5) };
    m.grid(finish, w, h, true, |u, t| {
        let (s, k) = (u * TAU).sin_cos();
        let (b, a) = (t * TAU).sin_cos();
        c + (x * k + V::Y * s) * (r + tube * a) - z * (tube * b)
    });
}

fn post(m: &mut Model, c: V, profile: &[(f32, f32)]) {
    let sides = if m.distant { 10 } else { 14 };
    m.turn(IRON, c, sides, profile);
}

pub(crate) fn railing(m: &mut Model) {
    let near = !m.distant;
    let half = PANEL / 2.;
    // A drawn handrail with a bead under each edge, worn round on top.
    m.grid(IRON, if near { 18 } else { 11 }, 1, true, |u, t| {
        let (s, c) = (u * TAU).sin_cos();
        let bead = 0.006 * (-((s + 0.45) * 5.).powi(2)).exp();
        let wide = round(c, 0.72) * (0.05 + bead);
        v(half - PANEL * t, RAIL - 0.032 + round(s, 0.8) * 0.032, wide)
    });
    for (y, h, d) in [
        (0.115, 0.013, 0.034),
        (0.862, 0.011, 0.03),
        (1.006, 0.013, 0.036),
    ] {
        m.block(
            IRON,
            V::Y * y,
            v(PANEL, h, d),
            if near { 0.003 } else { 0. },
        );
    }
    let foot = V::X * -half;
    post(
        m,
        foot,
        &[
            (0., 0.),
            (0.052, 0.),
            (0.054, 0.008),
            (0.047, 0.014),
            (0.026, 0.024),
            (0.021, 0.05),
            (0.033, 0.095),
            (0.034, 0.13),
            (0.021, 0.155),
            (0.0185, 0.22),
            (0.018, 0.44),
            (0.031, 0.475),
            (0.031, 0.505),
            (0.018, 0.54),
            (0.017, 0.80),
            (0.03, 0.845),
            (0.03, 0.88),
            (0.019, 0.90),
            (0.023, 1.02),
            (0.036, 1.05),
            (0.036, 1.08),
        ],
    );
    if near {
        for i in 0..4 {
            let d = radial(TAU * (i as f32 + 0.5) / 4.) * 0.04;
            m.oval(IRON, foot + d + V::Y * 0.014, v(0.008, 0.006, 0.008), 6);
        }
    }
    // Rings between the two top bars.
    for i in 0..7 {
        let x = (i as f32 - 3.) * 0.1 + 0.012;
        hoop(m, IRON, v(x, 0.934, 0.), V::X, 0.0595, 0.0052);
    }
    for x in [-0.29, -0.195, 0.195, 0.29] {
        // Square bar with a twist put in while it was hot.
        let turn = |y: f32| 5.5 * PI * ((y - 0.32) / 0.34).clamp(0., 1.);
        m.grid(IRON, 4, if near { 30 } else { 2 }, true, |u, t| {
            let y = mix(0.12, 0.86, t);
            let a = u * TAU + if near { turn(y) } else { 0. };
            v(x, y, 0.) + radial(a) * 0.0088
        });
        if near {
            for y in [0.31, 0.67] {
                m.oval(IRON, v(x, y, 0.), v(0.015, 0.011, 0.015), 8);
            }
        }
    }
    m.block(IRON, V::Y * 0.49, v(0.015, 0.75, 0.015), 0.);
    let steps = if near { 34 } else { 16 };
    for s in [-1., 1.] {
        for up in [-1., 1.] {
            let mid = v(0.0155 * s, 0.49, 0.);
            let path = scroll(
                mid,
                HALF_PI * up,
                0.44,
                [1.5 * -s * up, 84. * -s * up],
                steps,
            );
            let end = path[steps];
            bar(m, IRON, if near { 6 } else { 4 }, &path, |t| {
                0.0078 - 0.002 * t
            });
            if near {
                m.oval(IRON, end, V::splat(0.0125), 8);
            }
        }
    }
    // Collars clamp the scrolls, and a cast flower hides the joint.
    for y in [0.435, 0.545] {
        m.block(GILDED, V::Y * y, v(0.064, 0.013, 0.024), 0.002);
    }
    for z in [-1., 1.] {
        if near {
            for i in 0..8 {
                let a = TAU * i as f32 / 8.;
                let d = v(a.cos(), a.sin(), 0.);
                m.oval(
                    GILDED,
                    v(0., 0.49, z * 0.01) + d * 0.017,
                    v(0.009, 0.009, 0.006),
                    6,
                );
            }
        }
        m.oval(GILDED, v(0., 0.49, z * 0.012), v(0.011, 0.011, 0.009), 7);
    }
}

pub(crate) fn lantern(m: &mut Model) {
    let near = !m.distant;
    post(
        m,
        V::ZERO,
        &[
            (0.056, -0.012),
            (0.057, 0.006),
            (0.045, 0.012),
            (0.024, 0.021),
            (0.022, 0.032),
            (0.036, 0.041),
            (0.05, 0.046),
            (0.055, 0.052),
            (0.055, 0.058),
            (0., 0.06),
        ],
    );
    let (low, high) = (0.058, 0.2);
    let corner = |i: usize, r: f32, y: f32| radial(TAU * i as f32 / 6.) * r + V::Y * y;
    let glass = surface("filament", 0xffd6a0, 34, 0).lit(7).alpha(34);
    for i in 0..6 {
        let bar = [corner(i, 0.05, low), corner(i, 0.069, high)];
        m.rod(
            IRON,
            bar[0],
            bar[1],
            0.0042,
            0.0042,
            if near { 5 } else { 3 },
        );
        for (r, y, thick) in [
            (0.05, low, 0.0045),
            (0.065, 0.17, 0.0024),
            (0.069, high, 0.005),
        ] {
            m.rod(IRON, corner(i, r, y), corner(i + 1, r, y), thick, thick, 4);
        }
        m.grid(glass, 1, 1, false, |u, t| {
            let edge = |k: usize| corner(k, mix(0.048, 0.067, t), mix(low, high, t));
            edge(i).lerp(edge(i + 1), u)
        });
        // Six flat roof plates, dished like a bell, with a rolled eave.
        let roof = [
            (0.088, 0.194),
            (0.086, 0.203),
            (0.057, 0.222),
            (0.036, 0.247),
            (0.031, 0.262),
        ];
        m.grid(IRON, 1, roof.len() - 1, false, |u, t| {
            let (r, y) = roof[(t * 4.).round() as usize];
            corner(i, r, y).lerp(corner(i + 1, r, y), u)
        });
    }
    post(
        m,
        V::ZERO,
        &[
            (0.031, 0.258),
            (0.042, 0.266),
            (0.041, 0.273),
            (0.02, 0.284),
            (0.011, 0.297),
            (0.017, 0.309),
            (0.017, 0.32),
            (0.006, 0.33),
            (0.003, 0.352),
            (0., 0.353),
        ],
    );
    // A gas mantle on its burner.
    m.rod(GILDED, V::Y * 0.058, V::Y * 0.088, 0.009, 0.006, 8);
    m.oval(
        LIGHT,
        V::Y * 0.118,
        v(0.019, 0.036, 0.019),
        if near { 12 } else { 6 },
    );
}

/// Two flat bars with rings between them, along `x` from the centre `c`.
fn girder(m: &mut Model, c: V, x: V, length: f32) {
    let z = x.cross(V::Y);
    let size = |h: f32, d: f32| (x * length + z * d).abs() + V::Y * h;
    for y in [-0.074, 0.074] {
        m.block(IRON, c + V::Y * y, size(0.013, 0.058), 0.003);
    }
    let count = (length / 0.142).round() as usize;
    for i in 0..count {
        let along = ((i as f32 + 0.5) / count as f32 - 0.5) * length;
        hoop(m, IRON, c + x * along, x, 0.0625, 0.0056);
        if i % 4 == 0 && !m.distant {
            for s in [-1., 1.] {
                m.oval(GILDED, c + x * along + z * (0.006 * s), V::splat(0.014), 7);
            }
        }
    }
}

pub(crate) fn pergola(m: &mut Model) {
    let near = !m.distant;
    for s in [-1., 1.] {
        girder(m, v(s * BAY.x, BAY.y, 0.), V::Z, 5.4);
        girder(m, v(0., BAY.y, s * BAY.z), V::X, 6.2);
        for t in [-1., 1.] {
            let foot = v(s * BAY.x, 0., t * BAY.z);
            m.solid(foot + V::Y * 2., v(0.216, 4., 0.216));
            m.block(IRON, foot + V::Y * 0.016, v(0.27, 0.032, 0.27), 0.005);
            if near {
                for i in 0..4 {
                    let d = radial(TAU * (i as f32 + 0.5) / 4.) * 0.153;
                    m.disc(IRON, foot + d + V::Y * 0.036, 0.011, 0.012, 6);
                }
            }
            post(
                m,
                foot,
                &[
                    (0.128, 0.03),
                    (0.13, 0.06),
                    (0.112, 0.075),
                    (0.121, 0.10),
                    (0.122, 0.125),
                    (0.09, 0.155),
                    (0.083, 0.20),
                    (0.093, 0.235),
                    (0.104, 0.42),
                    (0.092, 0.56),
                    (0.076, 0.60),
                    (0.092, 0.615),
                    (0.092, 0.64),
                    (0.072, 0.655),
                ],
            );
            // Twelve flutes along a shaft with a slight swelling.
            m.grid(IRON, if near { 72 } else { 24 }, 12, true, |u, w| {
                let a = u * TAU;
                let y = mix(0.65, 3.44, w);
                let end = (w.min(1. - w) * 26.).min(1.);
                let r = 0.066 - 0.012 * w + 0.004 * (PI * w).sin();
                foot + radial(a) * (r - 0.0058 * end * (6. * a).cos().abs().sqrt()) + V::Y * y
            });
            post(
                m,
                foot,
                &[
                    (0.054, 3.43),
                    (0.078, 3.45),
                    (0.078, 3.475),
                    (0.058, 3.49),
                    (0.056, 3.55),
                    (0.063, 3.68),
                    (0.088, 3.78),
                    (0.118, 3.83),
                    (0.124, 3.85),
                    (0.124, 3.90),
                    (0.10, 3.92),
                    (0.05, 4.09),
                    (0.075, 4.12),
                    (0.086, 4.19),
                    (0.06, 4.27),
                    (0.012, 4.34),
                    (0., 4.42),
                ],
            );
            // Two rows of cast leaves round the bell of the capital.
            for i in 0..if near { 16 } else { 8 } {
                let upper = i % 2 == 1;
                let d = radial(TAU * i as f32 / if near { 16. } else { 8. });
                let side = V::Y.cross(d);
                let (y, tall) = if upper { (3.60, 0.21) } else { (3.50, 0.18) };
                m.grid(IRON, 4, 6, false, |u, w| {
                    let q = 2. * u - 1.;
                    let lobe = 0.8 + 0.2 * (w * 15.).cos();
                    let half = 0.024 * (PI * (0.12 + 0.82 * w)).sin().sqrt() * lobe;
                    let curl = 0.052 * w.powi(4);
                    let out = 0.062 + 0.026 * w + curl - 0.006 * q * q;
                    foot + d * out + side * (q * half) + V::Y * (y + tall * (w - 0.27 * w.powi(4)))
                });
            }
            let crown = v(0., BAY.y + 0.91, 0.);
            m.rod(IRON, foot + V::Y * 4.02, crown, 0.021, 0.021, 7);
            // Quarter brackets with a scroll in each corner.
            for (axis, reach) in [(-V::X * s, 0.86), (-V::Z * t, 0.86)] {
                let root = foot + V::Y * 3.08;
                let arch = |w: f32| {
                    let (b, a) = (w * HALF_PI).sin_cos();
                    root + axis * (0.055 + reach * (1. - a)) + V::Y * (0.835 * b)
                };
                let n = if near { 14 } else { 6 };
                m.tube(IRON, if near { 6 } else { 4 }, n, |w| (arch(w), 0.0135));
                let steps = if near { 30 } else { 10 };
                let curl = scroll(v(0.07, 3.9, 0.), -HALF_PI, 0.62, [1.2, 58.], steps);
                let curl: Vec<V> = curl
                    .iter()
                    .map(|p| foot + axis * p.x + V::Y * p.y)
                    .collect();
                bar(m, IRON, if near { 6 } else { 4 }, &curl, |w| {
                    0.0105 - 0.003 * w
                });
                m.oval(GILDED, curl[steps], V::splat(0.017), 8);
            }
        }
    }
    // The boss where the hip rods meet.
    m.oval(IRON, V::Y * (BAY.y + 0.91), v(0.075, 0.06, 0.075), 14);
    m.oval(GILDED, V::Y * (BAY.y + 1.02), v(0.034, 0.085, 0.034), 10);
}

pub(crate) fn form(kind: &str) -> Option<Form> {
    let (width, height, depth) = match kind {
        "railing" => (PANEL, RAIL, 0.11),
        "lantern" => (0.18, 0.353, 0.18),
        "pergola" => (6.3, 5.1, 5.5),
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
