//! Garden vessels thrown and cast in one piece, filled with planting soil.
use crate::model::*;

const EARTH: Finish = surface("earth", 0x35281f, 95, 0);
const STAIN: Finish = surface("earth", 0x1b1a14, 88, 0).alpha(62);

/// Where a vessel can be planted: the height and radius of its soil.
pub(crate) struct Bed {
    pub y: f32,
    pub r: f32,
}

/// A profile rounded at every authored point. A repeated point stays crisp.
/// Radius and height are in units of the rim radius and the full height.
fn turned(profile: &[(f32, f32)], t: f32) -> (f32, f32) {
    let last = profile.len() - 1;
    let x = t * (last - 1) as f32;
    let i = (x as usize).min(last - 2);
    let f = x - i as f32;
    let p = |k: usize| v(profile[k].0, profile[k].1, 0.);
    let a = if i == 0 { p(0) } else { (p(i) + p(i + 1)) / 2. };
    let b = if i + 2 == last {
        p(last)
    } else {
        (p(i + 1) + p(i + 2)) / 2.
    };
    let q = a.lerp(p(i + 1), f).lerp(p(i + 1).lerp(b, f), f);
    (q.x, q.y)
}

/// A festoon hung between rosettes with ribbon tails, pressed from a mould.
fn swag(a: f32, y: f32, r: f32) -> f32 {
    let lobes = 6.;
    let s = (a * lobes / TAU).rem_euclid(1.) * 2. - 1.;
    let hang = y - (0.735 - 0.17 * (1. - s * s));
    let thick = 0.047 * (1.25 - 0.8 * s * s);
    let fruit = 0.8 + 0.2 * (s * 27.).cos() * (hang / thick * 3.4 + s * 9.).cos();
    let rope = (1. - (hang / thick).powi(2)).max(0.).sqrt() * fruit * 0.024;
    let x = (1. - s.abs()) * r * PI / lobes;
    let d = v(x, (y - 0.745) * 0.72, 0.);
    let petals = 0.75 + 0.25 * (5. * d.x.atan2(d.y)).cos();
    let rosette = (1. - d.length() / (0.042 * petals)).max(0.).sqrt() * 0.022;
    let tail =
        (1. - (x / 0.011).powi(2)).max(0.).sqrt() * 0.009 * f32::from((0.5..0.735).contains(&y));
    rope.max(rosette).max(tail)
}

/// A full round vessel on the plane Y=0.
pub(crate) fn vessel(m: &mut Model, seed: u32, radius: f32, height: f32) -> Bed {
    let mut rng = Random::new(seed.wrapping_mul(977) + 11);
    let style = seed % 3;
    let profile: &[(f32, f32)] = match style {
        // Rolled terracotta with a wide band under the collar.
        0 => &[
            (0., 0.012),
            (0.66, 0.),
            (0.70, 0.),
            (0.725, 0.03),
            (0.72, 0.09),
            (0.71, 0.11),
            (0.735, 0.2),
            (0.765, 0.32),
            (0.795, 0.44),
            (0.82, 0.56),
            (0.84, 0.68),
            (0.85, 0.785),
            (0.85, 0.79),
            (0.90, 0.80),
            (0.905, 0.825),
            (0.87, 0.838),
            (0.87, 0.875),
            (0.90, 0.885),
            (0.975, 0.90),
            (1., 0.935),
            (0.995, 0.975),
            (0.96, 1.),
            (0.90, 0.985),
            (0.88, 0.95),
            (0.865, 0.85),
        ],
        // A cast urn: waisted foot, gadrooned bowl, overhanging lip.
        1 => &[
            (0., 0.012),
            (0.74, 0.),
            (0.76, 0.),
            (0.76, 0.06),
            (0.76, 0.065),
            (0.70, 0.08),
            (0.60, 0.115),
            (0.525, 0.17),
            (0.52, 0.215),
            (0.585, 0.225),
            (0.59, 0.255),
            (0.60, 0.27),
            (0.74, 0.315),
            (0.86, 0.40),
            (0.915, 0.51),
            (0.92, 0.62),
            (0.88, 0.73),
            (0.845, 0.795),
            (0.85, 0.82),
            (0.93, 0.85),
            (0.985, 0.88),
            (1., 0.92),
            (1., 0.955),
            (0.975, 0.995),
            (0.92, 1.),
            (0.88, 0.97),
            (0.865, 0.85),
        ],
        // A fluted drum between two plain mouldings.
        _ => &[
            (0., 0.012),
            (0.87, 0.),
            (0.89, 0.),
            (0.90, 0.02),
            (0.90, 0.075),
            (0.885, 0.09),
            (0.845, 0.10),
            (0.84, 0.13),
            (0.838, 0.2),
            (0.836, 0.32),
            (0.835, 0.46),
            (0.836, 0.60),
            (0.84, 0.72),
            (0.845, 0.765),
            (0.88, 0.78),
            (0.89, 0.80),
            (0.89, 0.815),
            (0.94, 0.83),
            (0.99, 0.86),
            (1., 0.90),
            (1., 0.955),
            (0.985, 0.99),
            (0.95, 1.),
            (0.895, 0.99),
            (0.88, 0.96),
            (0.865, 0.85),
        ],
    };
    let clay = [0xb27c5a, 0x9d9888, 0xb3a78f, 0xa06a4a, 0x8b8a80, 0xa99a83][seed as usize % 6];
    let finish = surface("weathered", clay, 84, 0);
    // Knocks gather on the rim and the foot, never in the middle of a wall.
    let chips: [(V, f32); 9] = std::array::from_fn(|i| {
        let rim = i < 6;
        let (r, y) = if rim {
            (radius, height * 0.985)
        } else {
            (radius * 0.75, 0.02)
        };
        let p = radial(rng.span(0., TAU)) * r + V::Y * y;
        (p, rng.span(0.016, if rim { 0.05 } else { 0.036 }))
    });
    let lean = (rng.span(0., TAU), rng.span(0.002, 0.007));
    let point = |a: f32, t: f32| {
        let (r, y) = turned(profile, t);
        let (r, y) = (r * radius, y * height);
        let level = y / height;
        let outside = t < 0.86;
        let relief = match style {
            0 if outside => swag(a, level, r),
            1 if outside && (0.25..0.62).contains(&level) => {
                let rise = (PI * (level - 0.25) / 0.37).sin().max(0.);
                0.017 * rise.sqrt() * (a * 14.).cos().abs().sqrt()
            }
            2 if outside && (0.13..0.74).contains(&level) => {
                // Flutes end in half rounds, so they narrow at both ends.
                let end = ((level - 0.13).min(0.74 - level) / 0.035).min(1.);
                let open = (1. - (1. - end) * (1. - end)).sqrt();
                let x = (a * 36. / TAU).rem_euclid(1.) * 2. - 1.;
                -0.0165 * (1. - (x / (0.86 * open).max(0.05)).powi(2)).max(0.).sqrt()
            }
            _ => 0.,
        };
        let hand = 0.0025 * (3. * a + 9. * level).sin() + lean.1 * level * (a - lean.0).cos();
        let mut p = radial(a) * (r + relief + hand * (r / radius)) + V::Y * y;
        for &(at, size) in &chips {
            let d = (p - at).length() / size;
            if d < 1. {
                // A flat, slightly rough break instead of a smooth dent.
                let rough = 1. + 0.3 * (a * 91.).sin() * (p.y * 310.).sin();
                let bite = (1. - d).min(0.45) * size * 0.62 * rough;
                p -= (radial(a) + V::Y * (level - 0.5)).normalize() * bite;
            }
        }
        p
    };
    let spans = profile.len() - 2;
    let (w, h) = if m.distant {
        (108, spans)
    } else {
        (204, spans * 3)
    };
    m.grid(finish, w, h, true, |u, t| point(u * TAU, t));

    let bed = Bed {
        y: height * 0.915,
        r: radius * 0.87,
    };
    if style == 0 {
        let r = radius * 0.72;
        m.turn(
            finish,
            V::ZERO,
            64,
            &[
                (r, 0.012),
                (r + 0.05, 0.014),
                (r + 0.062, 0.034),
                (r + 0.071, 0.037),
                (r + 0.078, 0.031),
                (r + 0.064, 0.004),
                (r + 0.05, 0.),
            ],
        );
    }
    // Water that runs through leaves a tide on the paving.
    m.grid(STAIN, 40, 1, true, |u, t| {
        let a = u * TAU;
        let spill = 1.22 + 0.1 * (2. * a + lean.0).sin() + 0.05 * (5. * a).sin();
        radial(a) * (radius * mix(spill, 0.6, t)) + V::Y * 0.004
    });
    soil(m, &mut rng, &bed);
    bed
}

fn soil(m: &mut Model, rng: &mut Random, bed: &Bed) {
    let phase = rng.span(0., TAU);
    let crumb = |p: V| {
        0.011 * ((p.x * 61. + phase).sin() * (p.z * 53.).cos() + (p.x * 23. - p.z * 31.).sin())
    };
    let ground = |a: f32, r: f32| {
        let p = radial(a) * (r * bed.r);
        // Pressed down along the wall where water collects.
        p + V::Y * (bed.y + 0.035 * (1. - r * r) - 0.016 * r.powi(6) + crumb(p) * (1. - r * r))
    };
    let (w, h) = if m.distant { (20, 3) } else { (56, 14) };
    m.grid(EARTH, w, h, true, |u, t| {
        ground(u * TAU, (1. - t).max(0.002) * 1.015)
    });
    let greys = [0x8d877a, 0x6c6a66, 0xa39a86, 0x7a6b5c].map(|c| surface("weathered", c, 74, 0));
    let moss = [0x4c5a27, 0x5d6a30].map(|c| surface("earth", c, 96, 0));
    let count = if m.distant { 8 } else { 46 };
    for i in 0..count {
        let r = rng.unit().sqrt() * 0.97;
        let a = rng.span(0., TAU);
        let p = ground(a, r);
        let cushion = i % 5 == 0;
        let size = if cushion {
            rng.span(0.03, 0.075)
        } else {
            rng.span(0.005, 0.021)
        };
        let (flat, knob) = (rng.span(0.42, 0.75), rng.span(0., TAU));
        let finish = if cushion { moss[i % 2] } else { greys[i % 4] };
        let n = if cushion { 14 } else { 7 };
        m.grid(finish, n, n / 2 + 1, true, |s, t| {
            let (b, c) = (PI * (t - 0.5)).sin_cos();
            let d = radial(TAU * s + knob) * c + V::Y * (b * flat);
            let lump = 1. + 0.16 * (d.x * 4.1 + knob).sin() * (d.z * 3.7 - knob).cos();
            p + d * (size * lump)
        });
    }
}

pub(crate) fn planter(m: &mut Model, seed: u32, f: Form) {
    m.solid(
        V::Y * (f.solid_height / 2.),
        v(f.width, f.solid_height, f.depth),
    );
    vessel(m, seed, f.width / 2., f.height);
}

pub(crate) fn form(seed: u32) -> Form {
    Form {
        width: 0.92,
        height: 0.72,
        depth: 0.92,
        // The planting stands above the rim.
        solid_height: 0.94,
        variation: Random::new(seed).unit(),
        repeat: 0,
    }
}
