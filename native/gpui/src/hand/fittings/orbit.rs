use super::*;

const AZURE: Finish = Finish("enamel", 0x177894, 0.17, 0.34, 0.54);
const SPARK: Finish = Finish("enamel", 0x9df7fa, 0.14, 0.19, 0.95);

// A rotating chapter ring needs a face on *both* sides. Keep the inside
// open and register the four stones to the graduations on the actual hoop.
pub(super) fn dial(m: &mut Form, r: f32, tube: f32, warm: bool) {
    let trim = if warm { GOLD } else { SILVER };
    let t = tube.min(13.);
    for sign in [-1., 1.] {
        let n = Vec3::Y * sign;
        m.rings(DIAL, 80, 4, |i, a| {
            let (rad, h) = [(0.76, 0.51), (0.71, 1.05), (-0.71, 1.05), (-0.76, 0.51)][i];
            let d = r + rad * t;
            vec3(sign * d * a.sin(), sign * h * tube, d * a.cos())
        });
        for i in 0..48 {
            let rot = Quat::from_rotation_y(TAU * i as f32 / 48.);
            let u = rot * Vec3::Z;
            let v = n.cross(u);
            let p = u * r + n * (1.044 * tube);
            if i % 12 == 0 {
                stamp(m, trim, p, u * t * 1.18, v * t * 1.05, 1.13);
                stamp(m, INK, p + n, u * t * 0.87, v * t * 0.72, 0.79);
                jewel(m, p + n * 1.74, n, t * 0.63, 2.15);
            } else if i % 4 == 0 {
                stamp(m, trim, p, u * t * 0.61, v * t * 0.224, 0.97);
                stamp(m, IVORY, p + n * 0.9, u * t * 0.39, v * t * 0.072, 0.42);
            } else {
                stamp(
                    m,
                    trim,
                    p + u * t * 0.28,
                    u * t * 0.293,
                    v * t * 0.096,
                    0.67,
                );
            }
        }
    }
}

// One opaque faceted table, light and dark facets below it.
pub(super) fn jewel(m: &mut Form, p: Vec3, n: Vec3, r: f32, h: f32) {
    let rot = Quat::from_rotation_arc(Vec3::Y, n);
    m.rings(AZURE, 8, 4, |i, a| {
        let (d, y) = [(0.87, -0.2), (1., 0.24), (0.62, 0.81), (0.23, 1.)][i];
        p + rot * vec3(a.sin() * d * r, h * y, a.cos() * d * r)
    });
    cap(m, 8, false);
    stamp(
        m,
        SPARK,
        p + n * h * 0.98,
        rot * Vec3::Z * r * 0.29,
        rot * Vec3::X * r * 0.23,
        0.38,
    );
}

// Stop the luminous hoop reading as a flat line edge-on. The collars turn
// with the hoop and leave the translucent spans between them exposed.
pub(super) fn clips(m: &mut Form, r: f32, t: f32) {
    for i in 0..8 {
        let rot = Quat::from_rotation_y(i as f32 * TAU / 8.);
        let p = rot * Vec3::Z * r;
        let axis = rot * Vec3::X;
        m.turn(
            BRASS,
            p,
            axis,
            &[
                (-t, 0.71 * t),
                (-0.82 * t, t * 1.22),
                (0.82 * t, t * 1.22),
                (t, t * 0.71),
            ],
        );
        m.turn(
            DIAL,
            p,
            axis,
            &[
                (-0.58 * t, t),
                (-0.47 * t, t * 1.32),
                (0.47 * t, t * 1.32),
                (0.58 * t, t),
            ],
        );
    }
}

pub(super) fn setting(m: &mut Form, r: f32) {
    m.rings(AZURE, 12, 7, |i, a| {
        let t = (i as f32 - 3.) * TAU / 12.;
        let k = a + t * 0.45;
        vec3(k.sin() * t.cos(), t.sin(), k.cos() * t.cos()) * r * 0.78
    });
    for sign in [-1., 1.] {
        let n = Vec3::Y * sign;
        let p = n * 0.91 * r;
        m.collar(BRASS, p, n, 0.52 * r, r * 0.22);
        jewel(m, p + n * 0.09 * r, n, 0.41 * r, r * 0.17);
    }
    for i in 0..6 {
        let a = TAU * i as f32 / 6.;
        m.tube(HONEY, 6, 13, |j| {
            let lat = (j as f32 / 12. - 0.5) * 2.23;
            let d = a + lat * 0.47;
            (
                vec3(lat.cos() * d.cos(), lat.sin(), lat.cos() * d.sin()) * r * 1.01,
                r * 0.054,
            )
        });
    }
}

// A planar arch centred over a longitudinal member has two unsupported
// feet. Join both to a common saddle; never bridge across a moving link.
pub(super) fn yoke(m: &mut Form, path: &[[f32; 3]], r: f32, at: Vec3, seats: &[Seat]) {
    if !(3..=8).contains(&path.len()) || !(5.0..=18.).contains(&r) {
        return;
    }
    let point = |i| Vec3::from(path[i]) * 1000.;
    if (2..path.len()).any(|i| point(i).distance(point(i - 2)) < 0.1) {
        return;
    }
    let ends = [point(0), point(path.len() - 1)];
    let mid = (ends[0] + ends[1]) * 0.5;
    let span = (ends[0].x - mid.x).abs();
    if span < r * 4.
        || (ends[0].y - ends[1].y).abs() > r * 0.25
        || path.iter().any(|p| (p[2] * 1000. - mid.z).abs() > r * 0.15)
        || !path.iter().any(|p| p[1] * 1000. - mid.y > span * 0.65)
    {
        return;
    }
    let Some(&Seat { center, half, .. }) = seats.iter().find(|seat| {
        let d = (seat.center - at - mid).abs();
        let s = seat.half;
        seat.round
            && d.x < r
            && d.y < s.y * 0.72
            && d.z + r < s.z
            && span > s.x * 1.6
            && span < s.x * 7.
    }) else {
        return;
    };
    let base = (center - at).with_z(mid.z);
    let d = half.x;
    m.turn(
        BLUED,
        base,
        Vec3::Z,
        &[
            (-1.6 * r, d - 1.),
            (-1.36 * r, d + 4.),
            (1.36 * r, d + 4.),
            (1.6 * r, d - 1.),
        ],
    );
    for end in ends {
        let side = (end.x - mid.x).signum();
        let foot = end + Vec3::Y * r * 0.65;
        m.collar(BLUED, foot, Vec3::Y, r * 1.3, r * 1.96);
        m.collar(
            HONEY,
            foot + Vec3::Y * r * 0.86,
            Vec3::Y,
            r * 1.38,
            r * 0.33,
        );
        m.tube(BRASS, 12, 15, |i| {
            let t = i as f32 / 14.;
            let p = foot.lerp(base + Vec3::X * d * side * 0.89, t)
                - Vec3::Y * 1.56 * r * (TAU * t * 0.5).sin();
            (p, r * (0.76 + 0.37 * (TAU * t).cos()))
        });
        screw(
            m,
            foot + Vec3::Z * r * 1.25,
            Vec3::Z,
            r * 0.67,
            0.52 * side,
            true,
        );
    }
    m.tube(DIAL, 8, path.len(), |i| {
        (point(i) + Vec3::Z * r * 0.89, r * 0.42)
    });
    for i in 1..path.len() - 1 {
        let p = point(i) + Vec3::Z * r * 0.8;
        m.collar(HONEY, p, Vec3::Z, r * 1.21, r * 0.68);
        m.collar(INK, p + Vec3::Z * r * 0.36, Vec3::Z, r * 0.85, r * 0.25);
        jewel(m, p + Vec3::Z * r * 0.45, Vec3::Z, r * 0.72, r * 0.32);
    }
}
