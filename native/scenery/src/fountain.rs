//! A three-tiered garden fountain in weathered stone. The host's fountain.wgsl
//! shades the water and finds the stone, the coins and the lamp below it. The
//! radius and level of each tier are shared with that and with its solver.
use crate::{blood, model::*, water::pearls};

const STONE: Finish = surface("weathered", 0x8f8878, 84, 0);
/// Where spray never lets it dry.
const WET: Finish = surface("weathered", 0x7d7768, 30, 0);
const PIPE: Finish = surface("aged bronze", 0x5d6047, 46, 58);
// `lit` tells the shader that this water has the sunken lamp beneath it.
const POOL: Finish = surface("pool", 0x33424a, 10, 0).lit(1);
const FLOW: Finish = surface("flow", 0xdfe6e6, 11, 0).alpha(60).lit(1);
const DROP: Finish = surface("foam", 0xdfe6e6, 20, 0).alpha(60).lit(1);
const DAMP: Finish = surface("wet ground", 0x1a1c20, 30, 0).alpha(80);

/// Ropes of water leave the lip as a sheet, round up and break into drops.
fn thread(m: &mut Model, rng: &mut Random, start: V, out: V, drop: f32, speed: f32, g: f32) -> V {
    let steps = 18;
    let track = blood::fall(drop, speed, g, steps);
    let side = V::Y.cross(out);
    let (lane, lean) = (rng.span(1., 60.).floor(), rng.span(-0.03, 0.03));
    let wide = rng.span(0.008, 0.034);
    let cord = rng.span(0.0022, 0.0058);
    let sides = if m.distant { 4 } else { 6 };
    m.mapped(FLOW, sides, steps - 1, true, |u, t| {
        let [z, y, travel] = track[(t * (steps - 1) as f32).round() as usize];
        let (s, c) = (u * TAU).sin_cos();
        // Surface tension draws the sheet into a cord about a hand below.
        let neck = (-9. * y).exp();
        let across = mix(cord, wide, neck);
        let deep = mix(cord, 0.0022, neck);
        let p = start + out * (z + deep * c) + side * (across * s + lean * t) - V::Y * y;
        (p, [lane + u, travel])
    });
    let [z, y, _] = *track.last().unwrap();
    start + out * z + side * lean - V::Y * y
}

/// Beads thrown up where water lands.
fn crown(m: &mut Model, rng: &mut Random, c: V, size: f32, count: usize) {
    for i in 0..count {
        let d = radial(rng.span(0., TAU));
        let phase = rng.unit();
        let r = rng.span(0.0012, 0.0042);
        if m.distant && i % 4 != 0 {
            continue;
        }
        let start = c + d * (rng.span(0.1, 0.9) * size) + V::Y * r;
        m.mapped(DROP, 5, 4, true, |u, t| {
            let (b, a) = (PI * (t - 0.5)).sin_cos();
            (
                start + (radial(u * TAU) * a + V::Y * (b * 1.3)) * r,
                [phase, size],
            )
        });
    }
}

/// A shallow bowl on its stem, carved with lobes underneath.
fn bowl(m: &mut Model, r: f32, y: f32, lobes: f32) {
    let profile = [
        (0.13, -0.262),
        (0.20, -0.262),
        (0.25, -0.25),
        (0.44, -0.226),
        (0.66, -0.176),
        (0.83, -0.112),
        (0.905, -0.07),
        (0.915, -0.055),
        (0.955, -0.052),
        (0.965, -0.04),
        (0.99, -0.034),
        (1.012, -0.02),
        (1.012, -0.004),
        (0.995, 0.007),
        (0.96, 0.008),
        (0.935, -0.004),
        (0.90, -0.06),
        (0.70, -0.125),
        (0.40, -0.158),
        (0., -0.168),
    ];
    let (sides, rows) = if m.distant { (60, 20) } else { (240, 52) };
    m.grid(WET, sides, rows, true, |u, t| {
        let a = u * TAU;
        let (reach, h) = turned(&profile, t);
        // Lobes start behind the stem and run out under the lip.
        let under = round(((h + 0.262) / 0.03).min((-0.066 - h) / 0.03), 1.);
        let under = under * f32::from(t < 0.5);
        let lobe = (0.5 * lobes * a).sin().abs().sqrt() - 0.62;
        let chip = 0.006 * (a * 7. + 2.).sin() * (a * 17.).sin();
        let size = reach * (1. + 0.045 * lobe * under) + chip * reach * 0.6;
        radial(a) * (size * r) + V::Y * (y + h - 0.012 * lobe * under)
    });
    let beads = (r * 74.) as usize;
    for i in 0..if m.distant { 0 } else { beads } {
        let d = radial(TAU * i as f32 / beads as f32);
        m.oval(
            WET,
            d * (r * 0.948) + V::Y * (y - 0.062),
            V::splat(0.0125),
            7,
        );
    }
}

fn basin(m: &mut Model, rng: &mut Random) {
    let fine = |near: usize, far: usize| if m.distant { far } else { near };
    let (sides, rows, blocks) = (fine(192, 64), fine(34, 18), 11);
    let (long, round_off) = (fine(12, 3), fine(18, 8));
    m.grid(STONE, sides, rows, true, |u, t| {
        let a = u * TAU;
        let (r, y) = turned(
            &[
                (1.02, 0.),
                (1.135, 0.),
                (1.142, 0.01),
                (1.142, 0.048),
                (1.13, 0.056),
                (1.085, 0.062),
                (1.066, 0.078),
                (1.066, 0.10),
                (1.072, 0.14),
                (1.092, 0.20),
                (1.112, 0.232),
                (1.118, 0.262),
                (1.12, 0.275),
            ],
            t,
        );
        // Upright flutes round the drum, closed at both ends.
        let face = ((y - 0.082) / 0.022).min((0.225 - y) / 0.022).clamp(0., 1.);
        let flute = (36. * a).cos().max(-0.35) + 0.35;
        radial(a) * (r - 0.011 * flute * face) + V::Y * y
    });
    // The coping is laid in curved blocks. Frost has taken some corners.
    for i in 0..blocks {
        let gap = 0.0022;
        let (from, to) = (i as f32, i as f32 + 1.);
        let [from, to] = [from, to].map(|k| (k + 0.13 * (k * 2.4).sin()) * TAU / blocks as f32);
        let to = if i + 1 == blocks { TAU } else { to };
        let (lift, bite) = (rng.span(-0.0016, 0.0016), rng.span(-0.01, 0.022).max(0.));
        let end = rng.unit() > 0.5;
        m.grid(STONE, round_off, long, true, |u, t| {
            let ease = (t * PI).sin().powf(0.18);
            let a = mix(from + gap, to - gap, t);
            // A rounded box in section, 13 cm wide and 6 cm deep.
            let (s, c) = (-u * TAU).sin_cos();
            let square = |x: f32| x.signum() * x.abs().powf(0.38);
            let near_end = if end { t } else { 1. - t };
            let worn = bite * (-near_end * 16.).exp() * f32::from(c > 0. && s > -0.2);
            let r = 1.108 + (0.069 * ease.max(0.2) - worn) * square(c);
            let y = 0.304 + lift + (0.031 * ease.max(0.2) - worn * 0.7) * square(s);
            radial(a) * r + V::Y * y
        });
    }
    // The wet inner wall, just below and above the water.
    m.grid(WET, sides / 2, 3, true, |u, t| {
        radial(u * TAU) * mix(1.062, 1.044, t) + V::Y * mix(0.30, 0.262, t)
    });
}

fn stem(m: &mut Model) {
    let sides = if m.distant { 32 } else { 96 };
    let post = |m: &mut Model, profile: &[(f32, f32)], rows: usize, carve: [f32; 2]| {
        m.grid(WET, sides, rows, true, |u, t| {
            let a = u * TAU;
            let (r, y) = turned(profile, t);
            // Leaves wrap the swelling of the baluster.
            let inside = ((y - carve[0]) / 0.03)
                .min((carve[1] - y) / 0.05)
                .clamp(0., 1.);
            let leaf = (4. * a).sin().abs().sqrt() * 0.022 - 0.006 * (28. * a).cos().abs();
            radial(a) * (r + leaf * inside) + V::Y * y
        });
    };
    post(
        m,
        &[
            (0.40, 0.14),
            (0.40, 0.30),
            (0.395, 0.325),
            (0.37, 0.335),
            (0.31, 0.342),
            (0.27, 0.36),
            (0.262, 0.385),
            (0.225, 0.40),
            (0.175, 0.43),
            (0.158, 0.47),
            (0.18, 0.49),
            (0.186, 0.502),
            (0.17, 0.515),
            (0.185, 0.55),
            (0.205, 0.61),
            (0.19, 0.67),
            (0.15, 0.705),
            (0.142, 0.72),
        ],
        44,
        [0.52, 0.70],
    );
    post(
        m,
        &[
            (0.21, 0.79),
            (0.21, 0.99),
            (0.205, 1.002),
            (0.165, 1.01),
            (0.125, 1.03),
            (0.10, 1.06),
            (0.092, 1.09),
            (0.106, 1.105),
            (0.108, 1.115),
            (0.096, 1.125),
            (0.112, 1.16),
            (0.122, 1.20),
            (0.108, 1.25),
            (0.082, 1.29),
            (0.078, 1.32),
        ],
        36,
        [1.13, 1.28],
    );
    post(
        m,
        &[
            (0.105, 1.40),
            (0.105, 1.58),
            (0.098, 1.592),
            (0.066, 1.60),
            (0.05, 1.625),
            (0.052, 1.66),
            (0.068, 1.69),
            (0.066, 1.72),
            (0.045, 1.74),
            (0.04, 1.755),
            (0., 1.757),
        ],
        26,
        [1.63, 1.73],
    );
    m.turn(
        PIPE,
        V::Y * 1.75,
        20,
        &[
            (0.044, 0.),
            (0.044, 0.01),
            (0.036, 0.016),
            (0.03, 0.018),
            (0., 0.014),
        ],
    );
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

/// A bronze pipe that stands in the water and leans over the basin.
fn nozzle(m: &mut Model, mouth: V, out: V) {
    let foot = (mouth + out * 0.045).with_y(0.19);
    m.tube(PIPE, 9, 9, |t| {
        let p = foot.lerp(mouth, t) + out * (0.02 * t * (1. - t));
        let collar = 0.0035 * (-((t - 0.8) * 16.).powi(2)).exp();
        (p, mix(0.011, 0.0065, t) + collar)
    });
}

pub(crate) fn fountain(m: &mut Model, seed: u32, f: Form, gravity: f32) {
    let mut rng = Random::new(seed);
    m.solid(V::Y * 0.166, v(f.width, 0.332, f.depth));
    m.solid(V::Y * 0.66, v(1.42, 1.12, 1.42));
    m.solid(V::Y * 1.296, v(0.78, 0.84, 0.78));
    basin(m, &mut rng);
    stem(m);
    let tiers = [
        (f.width * 0.5 - 0.116, 0.288),
        (0.704, 0.971),
        (0.373, 1.57),
    ];
    let mut impacts = [0.85, 0.529, 0.234];
    for i in 1..3 {
        let (r, y) = tiers[i];
        let (below, _) = tiers[i - 1];
        bowl(m, r, y, [0., 28., 20.][i]);
        let n = if i == 1 { f.repeat } else { 7 };
        let mut sum = 0.;
        for j in 0..n {
            let a = TAU * j as f32 / n as f32 + 0.35 * i as f32;
            for k in -2..=2 {
                let d = radial(a + (k as f32 + rng.span(-0.5, 0.5)) * 0.03 / r);
                let speed = rng.span(0.292, 0.440);
                let lip = d * (r + 0.004) + V::Y * (y + 0.004);
                if gravity < 0.06 {
                    let path =
                        |t: f32| lip + d * (speed * 2. * t) - V::Y * (19.62 * gravity * t * t);
                    pearls(m, &mut rng, path, 14);
                    sum += below + 1.;
                    continue;
                }
                // A shallower arc can clear the next tier. Continue until
                // a lower basin or the paving actually intercepts the jet.
                let hit = (0..i)
                    .rev()
                    .map(|k| tiers[k])
                    .find_map(|(radius, level)| {
                        let reach = (2. * (y - level) / (gravity * 9.81)).sqrt() * speed + r;
                        (reach < radius - 0.015).then_some(level)
                    })
                    .unwrap_or(0.01);
                let p = thread(m, &mut rng, lip, d, y - hit, speed, gravity);
                sum += p.x.hypot(p.z);
                crown(m, &mut rng, p, 0.05, 7);
            }
        }
        impacts[i - 1] = sum / (n * 5) as f32;
    }
    for ((r, y), impact) in tiers.into_iter().zip(impacts) {
        m.mapped(POOL, 85, 30, true, |u, t| {
            let x = r * (1. - t);
            (radial(u * TAU) * x + V::Y * y, [u * r * TAU, x - impact])
        });
    }
    for j in 0..19 {
        let d = radial(j as f32 * 2.39996);
        let high = rng.span(0.29, 0.59);
        let mouth = d * 0.029 + V::Y * 1.768;
        if gravity < 0.16 {
            let rise = (19.62 * high).sqrt();
            let path = |t: f32| mouth + d * (0.5 * t) + V::Y * (rise * t - 4.905 * gravity * t * t);
            pearls(m, &mut rng, path, 36);
            continue;
        }
        let reach = rng.span(0.10, 0.261);
        let thick = rng.span(0.006, 0.0135);
        let p = spout(m, mouth, d, reach, high, 1.57, thick, j as f32, gravity);
        crown(m, &mut rng, p, 0.045, 9);
    }
    for j in 0..f.repeat {
        let d = radial(TAU * (j as f32 + 0.5) / f.repeat as f32 + 0.35);
        let p = d * 0.93 + V::Y * 0.342;
        nozzle(m, p, d);
        if gravity < 0.16 {
            let path = |t: f32| p + d * (0.59 * t) + V::Y * (2.95 * t - 4.905 * gravity * t * t);
            pearls(m, &mut rng, path, 28);
            continue;
        }
        let hit = spout(m, p, -d, 0.435, 0.44, 0.288, 0.0065, j as f32, gravity);
        crown(m, &mut rng, hit, 0.05, 12);
    }
    // Spray drifts a metre and never dries. The rim of the patch is ragged.
    m.mapped(DAMP, 72, 6, true, |u, t| {
        (radial(u * TAU) * mix(1.12, 2.05, t) + V::Y * 0.0035, [u, t])
    });
}
