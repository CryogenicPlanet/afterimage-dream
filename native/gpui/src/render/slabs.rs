//! Surface maps drawn once at startup. Every map tiles, so a floor can cut each
//! stone from a different place, and its mips filter detail that a shader would
//! otherwise have to fade by hand. Channels hold data, never a finished colour.

pub(super) const SIDE: usize = 1024;

/// Decorrelated bits for one lattice point of a repeating grid.
fn lattice(x: i32, y: i32, period: i32, salt: u32) -> u32 {
    let (x, y) = (x.rem_euclid(period) as u32, y.rem_euclid(period) as u32);
    let mut h = x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77) ^ salt;
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    h ^ (h >> 15)
}
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Gradient noise in about -1..1, with `period` cells across the map.
fn noise([u, v]: [f32; 2], period: i32, salt: u32) -> f32 {
    const DIAG: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const SLOPE: [[f32; 2]; 8] = [
        [1., 0.],
        [-1., 0.],
        [0., 1.],
        [0., -1.],
        [DIAG, DIAG],
        [-DIAG, DIAG],
        [DIAG, -DIAG],
        [-DIAG, -DIAG],
    ];
    let (x, y) = (u * period as f32, v * period as f32);
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (x - i, y - j);
    let at = |dx: i32, dy: i32| {
        let g = SLOPE[(lattice(i as i32 + dx, j as i32 + dy, period, salt) >> 29) as usize];
        g[0] * (fx - dx as f32) + g[1] * (fy - dy as f32)
    };
    let ease = |t: f32| t * t * t * (t * (t * 6. - 15.) + 10.);
    let (s, t) = (ease(fx), ease(fy));
    1.5 * mix(mix(at(0, 0), at(1, 0), s), mix(at(0, 1), at(1, 1), s), t)
}
fn cloud(p: [f32; 2], period: i32, octaves: u32, salt: u32) -> f32 {
    let mut sum = 0.;
    let mut gain = 0.5;
    for i in 0..octaves {
        sum += gain * noise(p, period << i, salt + i * 31);
        gain *= 0.5;
    }
    sum
}

/// R broad veins, G hairlines, B drifting body tone, A crystal and pits.
/// Stone cracks along a few directions and later fills. Bend sets of parallel
/// planes with noise at every scale, then let each seam swell and pinch out.
pub(super) fn marble(u: f32, v: f32) -> [f32; 4] {
    let p = [u, v];
    let seam = |dir: [i32; 2], bend: f32, width: f32, open: f32, salt: u32| {
        // Whole turns of the direction keep the planes unbroken at the border.
        let along = u * dir[0] as f32 + v * dir[1] as f32;
        let f = along + bend * cloud(p, 2, 7, salt) + 0.5;
        let gap = (f - f.floor() - 0.5).abs() / (dir[0] as f32).hypot(dir[1] as f32);
        let body = step(open - 0.32, open + 0.34, 0.5 + cloud(p, 3, 3, salt + 7));
        let w = width * (0.15 + 1.5 * body * body) * (1. + 0.9 * noise(p, 31, salt + 9));
        body * ((1. - step(w * 0.35, w, gap)) + 0.34 * body * (1. - step(0., w * 7., gap)))
    };
    let broad = seam([2, 1], 1.35, 0.0058, 0.52, 101).max(seam([-1, 2], 1.7, 0.0042, 0.66, 211));
    let fine = (0.85 * seam([3, 4], 2.1, 0.0022, 0.42, 307))
        .max(0.7 * seam([-5, 3], 2.6, 0.0019, 0.45, 401))
        .max(0.5 * seam([7, 2], 3.4, 0.0016, 0.42, 503))
        .max(0.36 * seam([-4, -9], 4.1, 0.0015, 0.40, 557));
    let q = [u + 0.2 * cloud(p, 2, 4, 11), v + 0.2 * cloud(p, 2, 4, 988)];
    let tone = 0.5 + 0.75 * cloud(q, 3, 6, 601) + 0.18 * cloud(p, 24, 3, 701);
    let grit = 0.5 + 0.55 * cloud(p, 96, 3, 809);
    [broad.min(1.), fine.min(1.), tone, grit]
}

/// Height of split stone. Cleaving leaves shallow steps, then weather
/// rounds them off and opens pits.
pub(super) fn cleft(u: f32, v: f32) -> f32 {
    let p = [u, v];
    let swell = cloud(p, 3, 6, 31);
    let shelf = 4. * cloud(p, 5, 3, 37);
    let terrace = (shelf.floor() + step(0.62, 0.98, shelf - shelf.floor())) / 4.;
    let pit = step(0.34, 0.72, noise(p, 61, 41)) + 0.6 * step(0.3, 0.7, noise(p, 127, 43));
    0.26 * terrace + 0.55 * swell + 0.24 * cloud(p, 44, 4, 51) - 0.09 * pit
}

/// Coverage of one broad palmette petal. It grows from `root` at `lean`
/// radians from upright and curls by `curl` along its length. Ground shows as
/// an engraved outline inside the margin and a short central rib.
fn petal(p: [f32; 2], root: [f32; 2], lean: f32, long: f32, wide: f32, curl: f32) -> f32 {
    let (dx, dy) = (p[0] - root[0], p[1] - root[1]);
    let (s, c) = lean.sin_cos();
    let t = (dx * s + dy * c) / long;
    if !(0.0..=1.0).contains(&t) {
        return 0.;
    }
    let side = (dx * c - dy * s - curl * long * t * t).abs();
    // Narrow at the root, fullest two thirds along, and round at the tip.
    let swell = (t.powf(0.75) * (1. - t.powi(5))).max(0.) * 1.25;
    let half = wide * swell * (0.93 + 0.07 * (t * 19.).cos());
    let edge = |d: f32| 1. - step(-0.0016, 0.0016, d);
    let line = edge((side - half * 0.74).abs() - 0.0019) * step(0.18, 0.3, t);
    let rib = edge(side - 0.0034 * (1. - t)) * step(0.10, 0.2, t) * (1. - step(0.55, 0.7, t));
    edge(side - half) * (1. - line) * (1. - rib)
}

/// One drop repeat of the hotel's silk: an ogee trellis of leaves around a
/// pomegranate. 1 is satin figure, 0 is the ribbed ground.
fn silk_figure(u: f32, v: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    // The repeat is half as tall again as it is wide. The same motif sits in
    // the middle and, half a repeat along, at the corner.
    let (mut x, mut y) = (u - 0.5, 0.5 - v);
    if x.abs() > 0.25 + 0.25 * (TAU * y).cos() {
        x -= 0.5_f32.copysign(x);
        y -= 0.5_f32.copysign(y);
    }
    let p = [x.abs(), y * 1.5];
    let edge = |d: f32| 1. - step(-0.0018, 0.0018, d);
    let mut ink = 0_f32;
    let mut lay = |root: [f32; 2], lean: f32, long: f32, wide: f32, curl: f32| {
        let shape = petal(p, root, lean, long, wide, curl);
        let halo = petal(p, root, lean, long * 1.03, wide * 1.14, curl);
        ink = (ink * (1. - step(0., 0.5, halo))).max(shape);
    };
    // Trellis: laurel in pairs, climbing both flanks of the ogee.
    let rail = |y: f32| 0.25 + 0.25 * (TAU * y).cos();
    let rise = |y: f32| -0.25 * TAU * (TAU * y).sin() / 1.5;
    for i in 0..13 {
        let t = -0.46 + i as f32 * 0.074;
        let lean = rise(t).atan();
        for turn in [-0.52, 0.52] {
            lay([rail(t), t * 1.5], lean + turn, 0.098, 0.024, -0.22 * turn);
        }
    }
    // The palmette, back petals first so the front ones cut across them.
    lay([0.00, -0.17], 2.55, 0.23, 0.050, 0.30);
    lay([0.00, -0.17], PI, 0.27, 0.052, 0.);
    lay([0.02, -0.17], 1.95, 0.27, 0.062, -0.42);
    lay([0.02, -0.05], 1.38, 0.31, 0.070, -0.30);
    lay([0.02, -0.03], 0.95, 0.34, 0.074, -0.18);
    lay([0.01, 0.00], 0.50, 0.37, 0.078, -0.06);
    lay([0.00, 0.02], 0.00, 0.41, 0.082, 0.);
    // Fruit: a bright skin, a ground ring, then a diaper of seeds.
    let q = ((p[0] / 0.088).powi(2) + ((p[1] + 0.02) / 0.128).powi(2)).sqrt();
    let seeds = ((p[0] * 72. + p[1] * 52.).sin() * (p[0] * 72. - p[1] * 52.).sin()).abs();
    ink *= 1. - edge((q - 1.24) * 0.09);
    ink = ink.max(edge((q - 1.09).abs() * 0.09 - 0.0085));
    ink = ink.max(step(0.14, 0.34, seeds) * edge((q - 0.86) * 0.09));
    // The stem runs over the laurel.
    let d = (rail(y) - p[0]).abs() / rise(y).hypot(1.);
    ink = ink * (1. - edge(d - 0.0095)) + edge(d - 0.0058);
    ink.min(1.)
}

/// R silk figure, G slow wear, B fine grain, A long strokes along U.
pub(super) fn loom(u: f32, v: f32) -> [f32; 4] {
    let p = [u, v];
    let wear = 0.5 + 0.75 * cloud(p, 4, 5, 911);
    let grain = 0.5 + 0.7 * cloud(p, 48, 4, 1013);
    // Stretch the cells sixteen to one, for fibres, polish and combed paint.
    let along = [u + 0.02 * noise(p, 6, 1109), v];
    let mut stroke = 0.;
    let mut gain = 0.5;
    for i in 0..4 {
        let (a, b) = (4 << i, 64 << i);
        stroke += gain * strand(along, a, b, 1201 + i * 17);
        gain *= 0.62;
    }
    [silk_figure(u, v), wear, grain, 0.5 + 0.7 * stroke]
}
fn strand([u, v]: [f32; 2], across: i32, down: i32, salt: u32) -> f32 {
    let (x, y) = (u * across as f32, v * down as f32);
    let (i, j) = (x.floor(), y.floor());
    let at = |dx: i32, dy: i32| {
        let (x, y) = (
            (i as i32 + dx).rem_euclid(across),
            (j as i32 + dy).rem_euclid(down),
        );
        2. * unit(lattice(x, y, i32::MAX, salt)) - 1.
    };
    let (s, t) = (step(0., 1., x - i), step(0., 1., y - j));
    mix(mix(at(0, 0), at(1, 0), s), mix(at(0, 1), at(1, 1), s), t)
}

/// Depth of a century of small accidents on a polished surface. Short arcs run
/// in every direction, so whichever ones face a lamp ring its reflection.
pub(super) fn scratches() -> Vec<f32> {
    let mut depth = vec![0_f32; SIDE * SIDE];
    let mut state = 0x51ed_270b_u32;
    let mut roll = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as f32 / 16_777_216.
    };
    let side = SIDE as f32;
    for i in 0..2600 {
        let (mut x, mut y) = (roll() * side, roll() * side);
        let mut a = roll() * std::f32::consts::TAU;
        let turn = (roll() - 0.5) * 0.008;
        let long = i % 13 == 0;
        let steps =
            (if long { 160. } else { 24. } + roll() * if long { 420. } else { 110. }) as usize;
        let cut = 0.10 + roll().powi(4) * if long { 0.9 } else { 0.5 };
        for k in 0..steps {
            let t = k as f32 / steps as f32;
            let press = cut * (4. * t * (1. - t)).sqrt();
            let (i, j) = (x.floor(), y.floor());
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let w = (1. - (x - i - dx as f32).abs()) * (1. - (y - j - dy as f32).abs());
                let at = (j as usize + dy) % SIDE * SIDE + (i as usize + dx) % SIDE;
                depth[at] = depth[at].max(press * w);
            }
            a += turn;
            x = (x + a.cos()).rem_euclid(side);
            y = (y + a.sin()).rem_euclid(side);
            x = if x >= side { 0. } else { x };
            y = if y >= side { 0. } else { y };
        }
    }
    depth
}

/// Tangent-space slope of a tiling height field, stored like any normal map.
pub(super) fn slopes(height: &[f32], rise: f32) -> Vec<u8> {
    let at = |x: usize, y: usize| height[(y % SIDE) * SIDE + x % SIDE];
    let mut out = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let dx = (at(x + 1, y) - at(x + SIDE - 1, y)) * rise;
            let dy = (at(x, y + 1) - at(x, y + SIDE - 1)) * rise;
            let k = 1. / (1. + dx * dx + dy * dy).sqrt();
            for n in [-dx * k, -dy * k, k] {
                out.push(((n * 0.5 + 0.5).clamp(0., 1.) * 255. + 0.5) as u8);
            }
            out.push(255);
        }
    }
    out
}

/// Evaluate a map on every core. Rows are independent.
pub(super) fn draw<const N: usize, T: Send>(
    f: impl Fn(f32, f32) -> [f32; N] + Sync,
    encode: impl Fn(f32) -> T + Sync,
) -> Vec<T> {
    use rayon::prelude::*;
    (0..SIDE)
        .into_par_iter()
        .flat_map_iter(|y| {
            let (f, encode) = (&f, &encode);
            (0..SIDE).flat_map(move |x| {
                let side = SIDE as f32;
                f((x as f32 + 0.5) / side, (y as f32 + 0.5) / side).map(encode)
            })
        })
        .collect()
}
