//! One repeat spans +Z by four metres. For a row of bays the springs on
//! the near side of each repeat support the far end of the preceding one.
use crate::model::*;
const IRON: Finish = surface("wrought", 0x243e40, 42, 60);
const IRON_DARK: Finish = surface("wrought", 0x1e222c, 48, 62);
const FOOT: Finish = surface("weathered", 0x625554, 58, 8);
const SHADE: Finish = surface("opal", 0xffd289, 28, 6).lit(18);
const ROOF: Finish = surface("crystal", 0x85adbf, 21, 21).alpha(26);
const LAVENDER: Finish = surface("crystal", 0xa2aff2, 25, 28).alpha(34);
fn pier(m: &mut Model, c: V, h: f32, finish: Finish) {
    m.turn(
        FOOT,
        c,
        16,
        &[
            (0., 0.),
            (0.363, 0.),
            (0.372, 0.04),
            (0.372, 0.118),
            (0.327, 0.134),
            (0.302, 0.171),
            (0.278, 0.671),
            (0.296, 0.684),
            (0.299, 0.787),
            (0.245, 0.849),
            (0.211, 0.89),
            (0., 0.89),
        ],
    );
    m.block(FOOT, c + V::Y * 0.053, v(0.758, 0.106, 0.758), 0.014);
    m.turn(
        finish,
        c,
        24,
        &[
            (0.213, 0.84),
            (0.232, 0.897),
            (0.22, 0.933),
            (0.218, 1.088),
            (0.191, 1.149),
            (0.141, h - 0.648),
            (0.175, h - 0.6),
            (0.158, h - 0.543),
            (0.181, h - 0.376),
            (0.311, h - 0.224),
            (0.319, h - 0.156),
            (0.322, h - 0.084),
            (0.42, h - 0.032),
            (0.42, h + 0.02),
            (0., h + 0.02),
        ],
    );
    for j in 0..12 {
        let d = radial(TAU * j as f32 / 12.);
        m.rod(
            finish,
            c + V::Y * 1.161 + d * 0.185,
            c + V::Y * (h - 0.641) + d * 0.145,
            0.018,
            0.01,
            6,
        );
        m.arc(
            BRONZE,
            [
                c + V::Y * (h - 0.483) + d * 0.168,
                c + V::Y * (h - 0.23) + d * 0.22,
                c + V::Y * (h - 0.317) + d * 0.416,
                c + V::Y * (h - 0.206) + d * 0.329,
            ],
            0.021,
            0.009,
            9,
        );
    }
    for (y, r) in [
        (0.18, 0.312),
        (0.761, 0.299),
        (0.905, 0.23),
        (1.139, 0.192),
        (h - 0.598, 0.176),
        (h - 0.412, 0.186),
        (h - 0.171, 0.325),
        (h + 0.007, 0.421),
    ] {
        m.ring(BRONZE, c + V::Y * y, r, 0.013, 19);
    }
}
// A terminal frame is centred on its own origin. Reuse the same truss
// and feet without extending or double-drawing the last roof panel.
fn span(m: &mut Model, seed: u32, f: Form, rise: f32, finish: Finish, terminal: bool) {
    let inside = f.width * 0.5 - 0.41;
    let h = f.height - rise;
    let end = 0.5 * f.depth;
    let frame = if terminal { 0. } else { -end };
    let ribs = f.repeat as usize;
    let mut rng = Random::new(seed);
    let profile = |t: f32, z: f32, pad: f32| {
        let (s, c) = (t * PI).sin_cos();
        v(c * (inside + pad), h + (rise + pad) * s, z)
    };
    for side in [-1., 1.] {
        let x = side * inside;
        let on = v(x, 0., frame);
        pier(m, on, h, finish);
        m.solid(on + V::Y * (h * 0.5), v(0.715, h, 0.715));
        if terminal {
            continue;
        }
        for (y, w, height, mat) in [
            (h - 0.041, 0.49, 0.166, finish),
            (h + 0.144, 0.262, 0.237, finish),
            (h + 0.278, 0.361, 0.027, GOLD),
            (h + 0.331, 0.406, 0.081, IRON_DARK),
        ] {
            m.block(mat, v(x, y, 0.), v(w, height, f.depth), 0.013);
        }
        for z in [-1., 1.] {
            let base = v(x, h - 1.546, z * end);
            let peak = v(x, h - 0.117, z * 0.07);
            m.arc(
                finish,
                [base, base - V::Z * z * 0.083, peak + V::Z * 1.129 * z, peak],
                0.089,
                0.052,
                18,
            );
            let pivot = v(x, h - 0.442, z * (end - 0.645));
            m.apply(pivot, Quat::from_rotation_z(HALF_PI), |m| {
                m.ring(BRONZE, V::ZERO, 0.291, 0.02, 21)
            });
        }
        let p = v(x, h - 0.116, 0.);
        m.rod(IRON_DARK, p - V::Y * 0.539, p, 0.014, 0.014, 7);
        m.turn(
            finish,
            p,
            12,
            &[
                (0.011, -0.58),
                (0.211, -0.653),
                (0.223, -0.711),
                (0.201, -0.732),
                (0., -0.748),
            ],
        );
        m.oval(SHADE, p - V::Y * 0.804, v(0.143, 0.16, 0.143), 12);
        m.ring(GOLD, p - V::Y * 0.807, 0.145, 0.012, 16);
        // Rain downpipe hugging the outer face of each iron pier with bronze straps.
        if !m.distant {
            let pipe_x = x + side * 0.24;
            m.rod(
                IRON_DARK,
                v(pipe_x, 0.12, frame),
                v(pipe_x, h + 0.12, frame),
                0.036,
                0.036,
                10,
            );
            for y in [0.92, 2.25, h - 0.72] {
                m.ring(BRONZE, v(pipe_x, y, frame), 0.043, 0.008, 12);
            }
        }
    }
    for (offset, r, mat) in [
        (0., 0.094, finish),
        (-0.361, 0.073, finish),
        (0.091, 0.018, BRONZE),
    ] {
        m.tube(mat, 8, ribs * 2, |t| (profile(t, frame, offset), r));
    }
    // Triangulated spandrels carry the roof. Single crossbars are shared
    // between sections. No doubled glass or alternating depth fragments.
    for j in 0..ribs * 2 {
        let t = j as f32 / (ribs * 2) as f32;
        let c = profile(t, frame, -0.362);
        let e = profile(t + 0.5 / (ribs * 2) as f32, frame, -0.02);
        m.rod(finish, c, e, 0.028, 0.028, 6);
        m.rod(
            finish,
            profile(t + 1. / (ribs * 2) as f32, frame, -0.362),
            e,
            0.028,
            0.028,
            6,
        );
        if j % 2 == 0 {
            m.oval(GOLD, c, v(0.067, 0.075, 0.077), 7);
        }
    }
    let pin = profile(0.5, frame, -0.315);
    m.rod(BRONZE, pin, pin - V::Y * 0.276, 0.033, 0.021, 8);
    m.oval(SHADE, pin - V::Y * 0.36, v(0.136, 0.176, 0.136), 14);
    if terminal {
        return;
    }
    for j in 0..ribs {
        let u = j as f32 / ribs as f32;
        m.rod(
            finish,
            profile(u, -end, 0.044),
            profile(u, end, 0.044),
            0.039,
            0.039,
            7,
        );
        if j % 3 == 0 {
            m.rod(
                BRONZE,
                profile(u, -end, -0.003),
                profile(u, end, -0.003),
                0.011,
                0.011,
                6,
            );
        }
        let shade = if rng.unit() < 0.184 { LAVENDER } else { ROOF };
        m.grid(shade, 3, 1, false, |x, y| {
            profile(u + x / ribs as f32, mix(-end, end, y), 0.06)
        });
    }
    for k in 1..4 {
        m.tube(finish, 6, ribs * 2, |t| {
            (profile(t, -end + f.depth * k as f32 / 4., 0.058), 0.013)
        });
    }
}
pub(crate) fn concourse(m: &mut Model, seed: u32, f: Form, terminal: bool) {
    span(m, seed, f, 4.7, IRON_DARK, terminal)
}
pub(crate) fn greenhouse(m: &mut Model, seed: u32, f: Form, terminal: bool) {
    span(m, seed, f, f.height - f.solid_height, IRON, terminal)
}

// A single sheet fitted to the arched ribs, with bronze glazing bars on
// the outside. Its straight lower edge beds into the wall's transom.
pub(crate) fn fanlight(m: &mut Model, f: Form) {
    let spring = f.solid_height;
    let center = v(0., spring, 0.036);
    let edge = |t: f32| {
        let (s, c) = (t * PI).sin_cos();
        v(
            -(f.width * 0.5 - 0.41) * c,
            spring + (f.height - spring) * s,
            0.036,
        )
    };
    let steps = 2 * f.repeat as usize;
    m.grid(ROOF, steps, 1, false, |u, t| {
        let q = edge(u);
        v(q.x, mix(spring - 0.015, q.y, t), 0.)
    });
    for j in 1..12 {
        m.rod(IRON, center, edge(j as f32 / 12.), 0.029, 0.021, 7);
    }
    for (ratio, radius, finish) in [
        (0.31, 0.023, BRONZE),
        (0.72, 0.021, BRONZE),
        (1., 0.042, IRON),
    ] {
        m.tube(finish, 8, steps, |u| (center.lerp(edge(u), ratio), radius));
    }
    m.oval(GOLD, center, v(0.154, 0.154, 0.091), 16);
}
