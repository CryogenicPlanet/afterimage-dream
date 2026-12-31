//! What the bride left on the terrace: her veil, where it fell, and a letter.
use crate::model::*;

const NET: Finish = surface("tulle", 0xfaf4ea, 62, 0).alpha(90);
const PEARL: Finish = surface("pearl", 0xf3ead9, 19, 8);
const PAPER: Finish = surface("paper", 0xeadfc8, 86, 0);
const PRINT: Finish = surface("print", 0x3f3029, 80, 0);
const SEAL: Finish = surface("wax", 0x86141f, 27, 0);

const COLUMNS: usize = 40;
const ROWS: usize = 60;
/// Distance between neighbours on the cloth. The shader's net and lace use
/// the size this gives, 0.74 by 1.12 metres.
const PITCH: f32 = 0.019;

/// Let the veil fall from the hand and settle. It hangs in pleats at a slant,
/// so the hem lands first and the comb comes down some way behind it.
fn fallen_cloth(seed: u32) -> Vec<V> {
    const FOLDS: f32 = 5.;
    const SLANT: f32 = 0.6;
    /// Stone holds whatever pulls more gently than this in a step.
    const GRIP: f32 = 0.0014;
    let index = |i: usize, j: usize| j * COLUMNS + i;
    let mut rng = Random::new(seed.wrapping_add(5));
    let sway = rng.span(0., TAU);
    let long = (ROWS - 1) as f32 * PITCH;
    let mut p: Vec<V> = (0..ROWS * COLUMNS)
        .map(|k| {
            let (u, t) = (
                (k % COLUMNS) as f32 / (COLUMNS - 1) as f32,
                (k / COLUMNS) as f32 / (ROWS - 1) as f32,
            );
            let close = mix(0.16, 0.38, t.powf(0.7));
            let wide = COLUMNS as f32 * PITCH * close;
            let deep = wide / FOLDS / PI * (1. / close - 1.).sqrt();
            let a = FOLDS * TAU * u + 2.6 * t + sway + 0.7 * (3. * u + sway).sin();
            let pleat = deep * a.sin() * (1. + 0.3 * (7. * u).sin());
            v(
                (u - 0.5) * wide + 0.07 * (4.3 * t + sway).sin() * t,
                0.03 + long * (1. - t) * SLANT,
                pleat
                    + 0.1 * (5.1 * t + 2. * sway).sin()
                    + rng.span(0., 0.002)
                    + long * t * (1. - SLANT * SLANT).sqrt(),
            )
        })
        .collect();
    let mut old: Vec<V> = p
        .iter()
        .map(|p| *p - v(0.001, 0., 0.002) * (p.y / long))
        .collect();
    let mut links = Vec::new();
    for j in 0..ROWS {
        for i in 0..COLUMNS {
            for (di, dj, hold) in [
                (1, 0, 0.9),
                (0, 1, 0.9),
                (1, 1, 0.3),
                (-1, 1, 0.3),
                // Net is stiff for its weight. These keep its folds open.
                (2, 0, 0.18),
                (0, 2, 0.18),
                (4, 0, 0.008),
                (0, 4, 0.008),
                (3, 3, 0.008),
                (-3, 3, 0.008),
            ] {
                let (a, b) = (i as i32 + di, j as i32 + dj);
                if (0..COLUMNS as i32).contains(&a) && (b as usize) < ROWS {
                    let rest = PITCH * ((di * di + dj * dj) as f32).sqrt();
                    links.push((index(i, j), index(a as usize, b as usize), rest, hold));
                }
            }
        }
    }
    // Neighbours in space, found through a small table of cells.
    const GAP: f32 = 0.0105;
    const SLOTS: usize = 4096;
    const NONE: u16 = u16::MAX;
    let cell = |p: V| (p / GAP).floor().as_ivec3().to_array();
    let slot = |cell: [i32; 3]| {
        let [x, y, z] = cell.map(|n| n as u32);
        let mixed = x.wrapping_mul(73856093) ^ y.wrapping_mul(19349663) ^ z.wrapping_mul(83492791);
        mixed as usize % SLOTS
    };
    let mut heads = vec![NONE; SLOTS];
    let mut next = vec![NONE; p.len()];
    for _ in 0..240 {
        for (p, old) in p.iter_mut().zip(&mut old) {
            let step = (*p - *old) * 0.965 - V::Y * 0.001;
            *old = *p;
            *p += step.clamp_length_max(GAP * 1.4);
        }
        heads.fill(NONE);
        for k in 0..p.len() {
            let [x, y, z] = cell(p[k]);
            for n in 0..27 {
                let near = [x + n % 3 - 1, y + n / 3 % 3 - 1, z + n / 9 - 1];
                let mut other = heads[slot(near)];
                while other != NONE {
                    let i = other as usize;
                    other = next[i];
                    let apart =
                        (k / COLUMNS).abs_diff(i / COLUMNS) + (k % COLUMNS).abs_diff(i % COLUMNS);
                    let gap = p[k] - p[i];
                    let d = gap.length();
                    if apart > 1 && d < GAP && d > 1e-6 {
                        // Push the layers apart. Net also catches on net.
                        let slip = ((p[k] - old[k]) - (p[i] - old[i])) * 0.15;
                        let push = gap * (0.3 * (GAP - d) / d) - slip;
                        p[k] += push;
                        p[i] -= push;
                    }
                }
            }
            let own = slot([x, y, z]);
            next[k] = heads[own];
            heads[own] = k as u16;
        }
        for _ in 0..4 {
            for &(a, b, rest, hold) in &links {
                let gap = p[b] - p[a];
                let d = gap.length().max(1e-6);
                let pull = gap * (0.5 * hold * (d - rest) / d);
                p[a] += pull;
                p[b] -= pull;
            }
            // The first row is sewn along the comb and falls with it.
            let mid = p[COLUMNS / 2];
            for (i, p) in p.iter_mut().enumerate().take(COLUMNS) {
                *p = mid + V::X * (COMB * (i as f32 / (COLUMNS - 1) as f32 - 0.5));
            }
            for (p, old) in p.iter_mut().zip(&old) {
                if p.y < FLOOR {
                    let slide = (*p - *old).with_y(0.);
                    let free = (1. - GRIP / slide.length().max(1e-9)).max(0.);
                    *p = (*old + slide * free).with_y(FLOOR);
                }
            }
        }
    }
    // Lay the comb at the origin with the veil trailing along +Z.
    let comb = p[COLUMNS / 2];
    for p in &mut p {
        *p = v(comb.x - p.x, p.y, comb.z - p.z);
    }
    p
}
/// Width of the comb, and how high a single layer lies on the paving.
const COMB: f32 = 0.115;
const FLOOR: f32 = 0.0015;

pub(crate) fn veil(m: &mut Model, seed: u32) {
    let cloth = fallen_cloth(seed);
    let at = |i: i32, j: i32| {
        let i = i.clamp(0, COLUMNS as i32 - 1) as usize;
        let j = j.clamp(0, ROWS as i32 - 1) as usize;
        cloth[j * COLUMNS + i]
    };
    let curve = |p: [V; 4], f: f32| {
        let (a, b) = (p[1] + (p[2] - p[0]) / 6., p[2] - (p[3] - p[1]) / 6.);
        bezier([p[1], a, b, p[2]], f)
    };
    let fine = if m.distant { 1 } else { 2 };
    m.grid(
        NET,
        (COLUMNS - 1) * fine,
        (ROWS - 1) * fine,
        false,
        |u, t| {
            let (x, y) = (u * (COLUMNS - 1) as f32, t * (ROWS - 1) as f32);
            let (i, j) = (x as i32, y as i32);
            let row = |j: i32| {
                curve(
                    std::array::from_fn(|k| at(i + k as i32 - 1, j)),
                    x - i as f32,
                )
            };
            let p = curve(std::array::from_fn(|k| row(j + k as i32 - 1)), y - j as f32);
            p.with_y(p.y.max(FLOOR))
        },
    );
    // A gilt comb under a row of pearls holds the gathered end.
    let lift = cloth[COLUMNS / 2].y;
    m.apply(V::Y * (lift - 0.008).max(0.), Quat::IDENTITY, comb);
}

fn comb(m: &mut Model) {
    m.grid(GOLD, 24, 7, true, |u, t| {
        let (b, a) = (u * TAU).sin_cos();
        let x = 0.128 * (t - 0.5);
        let end = 1. - (2. * t - 1.).powi(8);
        v(
            x,
            0.013 + 0.0042 * b * end,
            -0.18 * x * x - 0.004 + 0.0034 * a * end,
        )
    });
    for i in 0..15 {
        let s = i as f32 / 14. - 0.5;
        let z = -0.0035 - 0.0028 * s * s;
        let r = 0.0052 - 0.0036 * s * s;
        m.oval(PEARL, v(0.12 * s, 0.0185 + r * 0.5, z), V::splat(r), 10);
        if i > 0 && !m.distant {
            let x = 0.12 * (s - 0.5 / 14.);
            let tooth = |t: f32| v(x, 0.012 - 0.0095 * t * t, z - 0.006 - 0.043 * t);
            m.tube(GOLD, 5, 5, |t| (tooth(t), 0.0011 * (1.2 - t)));
        }
    }
}

/// An envelope, flap side up. 0 is sealed, 1 has its letter pulled halfway
/// out and 2 lies open under whatever the host puts on it.
pub(crate) fn envelope(m: &mut Model, state: u32) {
    let (w, d) = (0.21, 0.136);
    let soft = |x: f32, z: f32| {
        let edge = ((1. - (x / w).powi(4)) * (1. - (z / d).powi(4))).max(0.);
        edge.sqrt()
    };
    // Both sheets bow round what is inside and touch along the edges.
    let top = move |x: f32, z: f32| {
        0.0024 + 0.0046 * soft(x, z) + 0.0006 * (x * 41. + 1.).sin() * (z * 37.).cos() * soft(x, z)
    };
    let sheet = |u: f32, t: f32| ((2. * u - 1.) * w, (1. - 2. * t) * d);
    m.grid(PAPER, 26, 18, false, |u, t| {
        let (x, z) = sheet(u, t);
        v(x, top(x, z), z)
    });
    // The cut edge of the paper all round.
    m.grid(PAPER, 88, 1, true, |u, t| {
        let a = u * TAU;
        let (s, c) = a.sin_cos();
        let k = 1. / (s / w).abs().max((c / d).abs());
        v(s * k, 0.0024 * t, c * k)
    });
    // Two side flaps meet under the bottom one, each a sheet thicker.
    let fold = |m: &mut Model, corners: [V; 3], lift: f32| {
        m.grid(PAPER, 10, 10, false, |u, t| {
            let p = corners[0].lerp(corners[1], u).lerp(corners[2], t);
            let near = (1. - t).min(1.);
            p.with_y(top(p.x, p.z) + 0.0005 + lift * (1. - near * near))
        });
    };
    let mid = v(0., 0., 0.012);
    fold(m, [v(-w, 0., -d), v(-w, 0., d), mid - V::X * 0.012], 0.0003);
    fold(m, [v(w, 0., d), v(w, 0., -d), mid + V::X * 0.012], 0.0003);
    fold(m, [v(-w, 0., d), v(w, 0., d), mid - V::Z * 0.016], 0.0012);
    let hinge = v(0., 0., -d);
    if state == 0 {
        fold(
            m,
            [hinge + V::X * w, hinge - V::X * w, v(0., 0., 0.05)],
            0.0026,
        );
    } else {
        // Opened out, the flap springs back up from its crease.
        m.grid(PAPER, 12, 10, false, |u, t| {
            let half = w * (1. - t).max(0.02);
            let z = -d - 0.125 * t;
            let y = 0.0024 + 0.034 * (t * 1.5).sin() - 0.006 * t * t;
            v((2. * u - 1.) * half, y, z)
        });
    }
    if state == 1 {
        letter(m);
    }
    // Sealing wax was pressed while soft, so a collar stands round the stamp.
    let at = v(-0.03, top(-0.03, 0.039) + 0.003, 0.039);
    let sides = if m.distant { 18 } else { 48 };
    m.mapped(SEAL, sides, 14, true, |u, t| {
        let a = u * TAU;
        let blob = 1. + 0.09 * (3. * a + 1.).sin() + 0.05 * (5. * a).cos() + 0.03 * (8. * a).sin();
        let r = 1. - t;
        let collar = (-((r - 0.76) / 0.13).powi(2)).exp();
        let rim = (1. - r.powi(8)).max(0.).sqrt();
        // A rose in the die: petals in two turns round a bud.
        let petals = (5. * a + if r > 0.33 { PI } else { 0. }).cos().abs().sqrt();
        let die = f32::from(r < 0.62) * 0.0011 * petals * (r * 19.).sin().abs();
        let y = (0.0052 * rim + 0.0034 * collar + die) - 0.003;
        (at + radial(a) * (0.034 * r * blob) + V::Y * y, [u, 1.])
    });
    m.mapped(SEAL, 12, 6, true, |u, t| {
        let (b, c) = (PI * (t - 0.5)).sin_cos();
        let p = radial(u * TAU) * c * v(0.0062, 0., 0.0085) + V::Y * (b * 0.0026);
        (v(0.012, at.y - 0.0022, 0.071) + p, [u, 1.])
    });
}

/// Folded in three once, so it will not lie flat.
fn letter(m: &mut Model) {
    let turn = Quat::from_rotation_y(0.09);
    m.apply(v(0.012, 0.0125, -0.03), turn, |m| {
        let page = |u: f32, t: f32| {
            let crease = ((t * 3.).fract() - 0.5).abs() * 2.;
            let y = 0.0035 * (1. - crease * crease) + 0.0045 * (t - 0.5).abs().powi(2) * 4.;
            v((u - 0.5) * 0.3, y, (0.5 - t) * 0.205)
        };
        m.grid(PAPER, 12, 30, false, page);
        let mut rng = Random::new(29);
        for i in 0..11 {
            let t = 0.88 - 0.068 * i as f32 - if i > 0 { 0.03 } else { 0. };
            let mut u = 0.1;
            let end = if i == 0 || i == 10 {
                0.4
            } else {
                rng.span(0.76, 0.9)
            };
            while u < end {
                let word = rng.span(0.03, 0.095);
                m.grid(PRINT, 2, 1, false, |a, b| {
                    page(u + word * a, t + 0.019 * b) + V::Y * 0.0004
                });
                u += word + 0.018;
            }
        }
    });
}
