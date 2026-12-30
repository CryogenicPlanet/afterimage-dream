use super::*;

// Only plain, capped shoulders from the spindle construction. Sculpted,
// tapered or fluted lathes retain every authored section.
pub(super) fn shaft(profile: &[(f32, f32)]) -> Option<(f32, f32, f32)> {
    let &[(0., lo), (_, l), (r, a), (r2, b), (_, h), (0., hi)] = profile else {
        return None;
    };
    (r >= 0.008
        && (r - r2).abs() < 0.00015
        && (l - lo).abs() < 0.00001
        && (h - hi).abs() < 0.00001
        && a < b
        && a >= lo
        && b <= hi)
        .then_some((1000. * r, 1000. * a, 1000. * b))
}

fn hoop(m: &mut Form, f: Finish, r: f32, c: f32, w: f32, rise: f32) {
    m.turn(
        f,
        Vec3::ZERO,
        Vec3::Y,
        &[
            (c - w, r - 0.32),
            (c - 0.72 * w, r + 0.84 * rise),
            (c - 0.53 * w, r + rise),
            (c + 0.53 * w, r + rise),
            (c + 0.72 * w, r + 0.84 * rise),
            (c + w, r - 0.32),
        ],
    );
}

// A ring on an existing shaft becomes a retaining band.
// Extend the shoulders sideways so the band meets the underlying metal.
pub(super) fn retainer(m: &mut Form, r: f32, t: f32, warm: bool) {
    let finish = if warm { HONEY } else { WORN };
    for sign in [-1., 1.] {
        let n = Vec3::Y * sign;
        m.turn(
            finish,
            Vec3::ZERO,
            n,
            &[
                (0.36 * t, r - 1.4 * t),
                (0.53 * t, r + t * 0.86),
                (0.92 * t, r + t * 0.82),
                (1.18 * t, r + t * 0.57),
                (1.58 * t, r - 1.4 * t),
            ],
        );
    }
    hoop(m, BLUED, r + t * 0.93, 0., t * 0.53, 0.72);
}

pub(super) fn barrel(
    m: &mut Form,
    r: f32,
    (a, b): (f32, f32),
    rear: f32,
    sign: f32,
    warm: bool,
    backed: bool,
) {
    let span = b - a;
    let edge = if warm { GOLD } else { WORN };
    let w = (r * 0.13).min(5.2);
    let flute = (0.15 * r).min(3.6);
    // Raised, tapered lands run below the larger existing spindle collars.
    // Each end swells into a stepped shoulder, inside the original length.
    for (end, dir) in [(a, 1.), (b, -1.)] {
        let k = end + dir * (w * 2.43);
        hoop(m, BLUED, r, k, w * 2.37, flute * 1.4);
        hoop(m, edge, r, k - dir * w * 0.85, w * 0.51, flute * 1.63);
        hoop(m, HONEY, r, k + dir * w * 0.91, w * 0.47, flute * 1.56);
    }
    let width = (r * 0.19).min(9.);
    for i in 0..8 {
        let rot = Quat::from_rotation_y(TAU * (i as f32 + 0.5) / 8.);
        let center = rot * vec3(0., (a + b) * 0.5, r - 0.24);
        let run = span * 0.5 - w * 3.4;
        stamp(
            m,
            BLUED,
            center,
            rot * Vec3::X * width,
            Vec3::Y * run,
            flute,
        );
        if r > 21. {
            stamp(
                m,
                edge,
                center + rot * Vec3::Z * (flute - 0.08),
                rot * Vec3::X * 0.91,
                Vec3::Y * run * 0.95,
                0.54,
            );
        }
    }
    if r < 18. {
        return;
    }
    let p = Vec3::Y * rear;
    let n = Vec3::Y * sign;
    // Annular return, recessed chapter ring and a captive, bevelled boss.
    // Offset the face by a few millimetres only; the bore stays untouched.
    let mut face = |f, section: &[(f32, f32)]| {
        let rows = section.iter().map(|&(d, k)| (d, k * r)).collect::<Vec<_>>();
        m.turn(f, p, n, &rows);
    };
    face(
        BLUED,
        &[
            (-8., 0.96),
            (-6., 1.045),
            (-3., 1.066),
            (0.8, 1.04),
            (3.5, 0.97),
            (4., 0.9),
            (3., 0.63),
            (1.4, 0.57),
            (0.5, 0.),
        ],
    );
    face(
        HONEY,
        &[(-2.8, 1.05), (-1.8, 1.075), (0., 1.072), (1.1, 1.03)],
    );
    if backed {
        // The wood occupies the centre. Seat a retaining flange against it
        // with turned-down screw heads and interrupted brass lock marks.
        face(
            WORN,
            &[(3.8, 0.925), (4.43, 0.905), (4.55, 0.71), (3.4, 0.68)],
        );
        face(INK, &[(3.8, 0.71), (4.9, 0.68), (4.9, 0.58), (1.7, 0.52)]);
        for i in 0..8 {
            let rot = Quat::from_rotation_y((i as f32 + 0.5) * TAU / 8.);
            let u = rot * Vec3::Z;
            let center = p + n * 4.42 + u * r * 0.81;
            screw(m, center, n, (r * 0.085).min(6.), i as f32 * 0.81, true);
            let mark = rot * Quat::from_rotation_y(TAU / 16.) * Vec3::Z;
            stamp(
                m,
                INK,
                p + n * 4.46 + mark * r * 0.81,
                mark * r * 0.068,
                n.cross(mark) * r * 0.14,
                0.51,
            );
            stamp(
                m,
                HONEY,
                p + n * 4.94 + mark * r * 0.81,
                mark * r * 0.021,
                n.cross(mark) * r * 0.108,
                0.36,
            );
        }
        return;
    }
    face(INK, &[(3.5, 0.93), (4.3, 0.91), (4.3, 0.67), (3., 0.64)]);
    face(BRASS, &[(3.4, 0.69), (5., 0.65), (5.1, 0.58), (4., 0.54)]);
    face(
        DIAL,
        &[(3., 0.58), (4.6, 0.54), (4.7, 0.34), (3., 0.31), (2.2, 0.)],
    );
    for i in 0..24 {
        let rot = Quat::from_rotation_y(i as f32 * TAU / 24.);
        let u = rot * Vec3::Z;
        let v = n.cross(u);
        let (len, width) = if i % 3 == 0 {
            (0.098, 0.028)
        } else {
            (0.047, 0.017)
        };
        stamp(
            m,
            if i % 3 == 0 { GOLD } else { WORN },
            p + n * 4.25 + u * r * 0.79,
            u * r * len,
            v * r * width,
            0.69,
        );
        if i % 3 == 0 {
            stamp(
                m,
                HONEY,
                p + n * 4.6 + u * 0.404 * r,
                u * 0.142 * r,
                v * 0.044 * r,
                0.73,
            );
        }
    }
    m.collar(INK, p + n * 3.5, n, 0.32 * r, 3.8);
    m.collar(WORN, p + n * 5.34, n, 0.235 * r, 1.6);
    orbit::jewel(m, p + n * 6.01, n, 0.165 * r, 1.47);
}
