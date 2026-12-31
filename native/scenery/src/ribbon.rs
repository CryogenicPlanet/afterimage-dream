//! The part of a bouquet that a hand holds: stems laid in a spiral, bound with
//! satin ribbon and tied in a bow. One unit is 20 cm. +Y runs up the stems and
//! +Z faces away from whoever carries it.
use crate::model::*;

/// U crosses the ribbon and V counts its widths. From U=1 on, the next turn of a
/// binding lies over the far edge.
const SATIN: Finish = surface("ribbon", 0xefe2d0, 34, 0);
const PEARL: Finish = surface("pearl", 0xf3ead9, 19, 8);
const STEMS: [Finish; 3] = [
    surface("leaf", 0x3e5a2b, 57, 0),
    surface("leaf", 0x5a7238, 57, 0),
    surface("leaf", 0x4a4a26, 62, 0),
];
const PITH: Finish = surface("leaf", 0xa9b27c, 72, 0);

/// Where the bow is tied, and where both tails hang from.
pub const BOW: V = v(0.012, -0.12, 0.131);

/// A flat ribbon along `path`, which takes the way along and across. It is
/// `ratio` times as long as it is wide.
fn strip(
    m: &mut Model,
    (long, wide): (usize, usize),
    ratio: f32,
    under: f32,
    path: impl Fn(f32, f32) -> V,
) {
    m.mapped(SATIN, wide, long, false, |u, t| {
        (path(t, 2. * u - 1.), [under + 0.98 * u, t * ratio])
    });
}

pub(crate) fn handle(m: &mut Model, level: usize) {
    let mut rng = Random::new(77);
    // The stems cross under the binding and spread at both ends.
    let girth = |y: f32| 0.070 + 0.62 * (y - 0.36).max(0.) + 0.5 * (-0.32 - y).max(0.);
    for i in 0..[24, 14, 9][level] {
        let a = i as f32 * 2.39996;
        let deep = rng.span(0.35, 1.);
        // Cut to one length by eye.
        let low = rng.span(-0.74, -0.58);
        let gauge = rng.span(0.012, 0.021) * [1., 1.3, 1.6][level];
        let at = |y: f32| radial(a + 1.5 * y) * (girth(y) * deep) + V::Y * y;
        m.tube(STEMS[i % 3], [6, 4, 3][level], [9, 4, 2][level], |t| {
            (at(mix(low, 0.76, t)), gauge * mix(1., 0.75, t))
        });
        if level == 0 {
            m.oval(PITH, at(low), v(gauge, 0.003, gauge), 6);
        }
    }
    // Each turn of the ribbon overlaps the one below it.
    let turns = 6.5;
    let cuts = [(170, 3), (62, 1), (34, 1)][level];
    strip(m, cuts, 40., 1., |t, s| {
        let a = -t * turns * TAU;
        let y = mix(-0.33, 0.37, t) + 0.072 * s + 0.006 * (a * 0.7).sin();
        let r = 0.096 + 0.05 * (y - 0.02).powi(2) - 0.011 * s + 0.0022 * (a * 3.1).sin();
        radial(a) * r + V::Y * y
    });
    if level == 0 {
        // Pearl-headed pins hold the end of it down.
        for i in 0..4 {
            let y = 0.31 - 0.075 * i as f32;
            let p = radial(0.42 + 0.05 * (i % 2) as f32) * 0.106 + V::Y * y;
            m.oval(PEARL, p, V::splat(0.0135), 8);
        }
    }
    let cuts = [(26, 5), (10, 2), (5, 1)][level];
    for side in [-1., 1.] {
        let (reach, sag) = if side > 0. {
            (0.31, 0.34)
        } else {
            (0.27, 0.52)
        };
        let turn = Quat::from_rotation_z(-side * sag) * Quat::from_rotation_x(0.42);
        m.apply(BOW, turn, |m| {
            strip(m, cuts, 7., 0., |t, s| {
                // Out along the front, round, and back behind itself.
                let (b, a) = (PI * t).sin_cos();
                let full = b.max(0.).powf(0.7);
                let gather = (1. - full) * (s * 7.).sin() * 0.012;
                let half = 0.022 + 0.034 * full;
                v(
                    side * reach * b,
                    s * half * (1. + 0.12 * a),
                    0.115 * (TAU * t).sin() * (1. - 0.25 * s * s) + gather + 0.012,
                )
            });
        });
    }
    // The knot is one more turn of the same ribbon, drawn tight.
    strip(m, [(14, 4), (8, 2), (5, 1)][level], 3., 0., |t, s| {
        let a = t * TAU;
        let tuck = 1. - 0.16 * s * s + 0.05 * (s * 9.).sin();
        BOW + v(
            s * 0.036,
            a.cos() * 0.046 * tuck,
            a.sin() * 0.036 * tuck + 0.014,
        )
    });
}

/// One loose end. Hangs from the origin along -Y with its face toward +Z.
pub(crate) fn tail(m: &mut Model, seed: u8, level: usize) {
    let mut rng = Random::new(seed as u32 * 31 + 5);
    let (length, phase) = (rng.span(1.55, 1.9), rng.span(0., TAU));
    let way = if seed.is_multiple_of(2) { 1. } else { -1. };
    let cuts = [(56, 4), (20, 2), (8, 1)][level];
    strip(m, cuts, 17., 0., |t, s| {
        // It remembers the spool: the turns tighten toward the free end.
        let turn = way * (0.35 + 2.1 * t * t + 0.75 * (4.6 * t + phase).sin() * t.sqrt());
        let (b, a) = turn.sin_cos();
        let wave = v(
            way * (0.09 * t.sqrt() + 0.055 * (5.2 * t + phase).sin() * t),
            0.,
            0.06 * (t * 3.6).min(1.) + 0.075 * (6.1 * t + 1.3 * phase).sin() * t,
        );
        // Swallow-tailed, so the threads cannot run.
        let y = -length * t - 0.075 * s.abs() * ((t - 0.9) * 10.).max(0.);
        let half = 0.052 * (0.45 + 0.55 * (t * 9.).min(1.));
        let cup = 0.014 * (1. - s * s) * (3. * t + phase).cos();
        wave + v(a * s * half - b * cup, y, b * s * half + a * cup)
    });
}
