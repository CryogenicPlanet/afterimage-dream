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
pub(crate) fn pearls(m: &mut Model, rng: &mut Random, path: impl Fn(f32) -> V, count: usize) {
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
