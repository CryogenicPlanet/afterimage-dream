use super::*;

// The foot must land on top of a longer centred support. Exclude ribs,
// offset controls and raised boxes too long to be individual blades.
pub(super) fn footing(at: Vec3, s: Vec3, seats: &[Seat]) -> Option<f32> {
    if s.min_element() < 4. || s.max_element() > 46. || s.z > 2.7 * s.x.max(s.y) {
        return None;
    }
    seats
        .iter()
        .filter_map(
            |&Seat {
                 center: c, half, ..
             }| {
                let floor = c.y + half.y - at.y;
                let delta = (at - c).abs();
                (delta.x < 0.23 * half.x
                    && s.x <= half.x
                    && s.z < 0.36 * half.z
                    && delta.z + 0.45 * s.z < half.z
                    && (-4.5..s.y * 0.8).contains(&(floor + s.y)))
                .then_some(floor)
            },
        )
        .max_by(f32::total_cmp)
}

pub(super) fn sight(m: &mut Form, s: Vec3, floor: f32, warm: bool) {
    let (x, z) = (s.x, s.z);
    let h = s.y - floor;
    let bed = if warm { HONEY } else { BLUED };
    let trim = if warm { GOLD } else { SILVER };
    let at = |a, b, c| vec3(a * x, floor + b * h, c * z);
    m.fillet(
        bed,
        at(0., 0.12, 0.),
        vec3(2. * x, h * 0.31 + 1.6, 2. * z),
        h * 0.1,
        Quat::IDENTITY,
    );
    if s.y > 1.35 * s.x && s.z < s.y {
        let r = (x + 3.8).min(h * 0.33);
        let c = Vec3::Y * (s.y - r);
        let d = z * 0.59;
        let foot = floor + h * 0.14;
        let shoulder = c.y - 0.83 * r;
        m.fillet(
            bed,
            Vec3::Y * ((foot + shoulder) * 0.5),
            vec3(1.26 * x, shoulder - foot, 1.35 * z),
            2.,
            Quat::IDENTITY,
        );
        m.fillet(
            trim,
            Vec3::Y * (floor + h * 0.26),
            vec3(1.56 * x, h * 0.06, 1.51 * z),
            0.8,
            Quat::IDENTITY,
        );
        m.turn(
            bed,
            c,
            Vec3::Z,
            &[
                (-d, r * 0.73),
                (-d, r * 0.92),
                (-d * 0.79, r),
                (d * 0.8, r),
                (d, r * 0.93),
                (d, r * 0.73),
                (d * 0.86, r * 0.67),
                (-d * 0.89, r * 0.67),
                (-d, r * 0.73),
            ],
        );
        m.turn(
            trim,
            c,
            Vec3::Z,
            &[
                (d - 0.1, r * 0.75),
                (d + 0.45, r * 0.78),
                (d + 0.45, r * 0.91),
                (d - 0.1, r * 0.92),
            ],
        );
        m.fillet(
            BLUED,
            c - Vec3::Y * r * 0.46,
            vec3(0.34 * r, 1.07 * r, d),
            0.6,
            Quat::IDENTITY,
        );
        m.collar(IVORY, c + Vec3::Z * (d * 0.52), Vec3::Z, r * 0.21, d * 0.35);
        return;
    }
    // Paired, swept ears with a real sight channel. A recessed cross screw
    // and silver datum are visible even when the shoulder is in shadow.
    m.fillet(
        INK,
        at(0., 0.265, 0.),
        vec3(x * 1.83, h * 0.15, z * 1.63),
        1.,
        Quat::IDENTITY,
    );
    for side in [-1., 1.] {
        let sections = [
            (-0.73, 0.41, 0.54),
            (-0.48, 0.76, 0.91),
            (0.33, 1., 1.),
            (0.71, 1., 1.),
            (0.83, 0.88, 0.9),
            (0.83, 0.86, 0.86),
        ];
        m.rings(bed, 20, sections.len(), |i, a| {
            let (depth, top, w) = sections[i];
            let y = 0.5 + 0.5 * a.sin().abs().powf(0.42).copysign(a.sin());
            let u = a.cos().abs().powf(0.39).copysign(a.cos());
            at(
                side * (0.55 + 0.078 * y) + w * 0.349 * u,
                0.21 + (top - 0.21) * y,
                depth,
            )
        });
        cap(m, 20, true);
        let cheek = at(side * 0.62, 0.66, 0.831);
        let r = (x * 0.20).min(h * 0.19);
        m.collar(trim, cheek, Vec3::Z, r, 1.3);
        m.collar(INK, cheek + Vec3::Z * 0.56, Vec3::Z, r * 0.81, 0.73);
        m.collar(IVORY, cheek + Vec3::Z * 0.97, Vec3::Z, r * 0.58, 0.55);
        let ax = Vec3::X * side;
        let p = at(side * 0.9, 0.48, 0.32);
        m.collar(WORN, p, ax, r * 1.65, 2.5);
        screw(m, p + ax * 1.15, ax, 1.3 * r, side * 0.83, true);
        stamp(
            m,
            trim,
            at(side * 0.61, 0.99, 0.47),
            Vec3::Z * z * 0.2,
            Vec3::X * r * 0.3,
            0.42,
        );
    }
    stamp(
        m,
        HONEY,
        at(0., 0.15, 0.996),
        Vec3::X * x * 0.24,
        Vec3::Y * h * 0.047,
        0.49,
    );
}

// A stock extends rearward from a metal body, with enough engagement for a
// ferrule. Leave hand posts, fore-ends and free-standing wood boxes intact.
pub(super) fn tenon(at: Vec3, s: Vec3, seats: &[Seat]) -> Option<f32> {
    if s.x < 14. || s.y < 18. || s.z < 52. || s.z < 1.25 * s.x.max(s.y) {
        return None;
    }
    seats
        .iter()
        .filter_map(
            |&Seat {
                 center: c, half, ..
             }| {
                let join = c.z + half.z - at.z;
                ((at.x - c.x).abs() < s.x * 0.34
                    && (at.y - c.y).abs() < s.y + half.y * 0.4
                    && half.x > s.x * 0.6
                    && (-s.z..0.).contains(&join))
                .then_some(join)
            },
        )
        .max_by(f32::total_cmp)
}

pub(super) fn stock(m: &mut Form, s: Vec3, join: f32, color: Option<&str>) {
    let stain = color
        .and_then(|c| u32::from_str_radix(c.trim_start_matches('#'), 16).ok())
        .unwrap_or(0x6c402a);
    let wood = Finish("walnut", stain, 0.32, 0.06, 0.13);
    let heel = Finish("leather", 0x3b2220, 0.54, 0.03, 0.12);
    let span = s.z - join;
    // Sweep a rounded, rising comb between the socket and the heel.
    let point = |t: f32, a: f32, pad: f32| {
        let u = t.max(0.);
        let waist = (-((u - 0.27) * 4.45).powi(2)).exp();
        let w = s.x * (1. - 0.22 * waist) + pad;
        let h = s.y * (1. - 0.15 * waist) + pad;
        let x = a.cos().abs().powf(0.59).copysign(a.cos());
        let y = a.sin().abs().powf(0.62).copysign(a.sin());
        vec3(w * x, h * y - s.y * 0.08 * (1. - u), join + span * t)
    };
    let start = (-s.z - join) / span;
    let mut rows = vec![(start, 0.001), (start, 0.96)];
    if start < -0.0001 {
        rows.push((start * 0.82, 1.));
    }
    for i in 0..=20 {
        rows.push((i as f32 / 20., 1.));
    }
    rows.push((1., 0.001));
    m.rings(wood, 32, rows.len(), |i, a| {
        let (t, scale) = rows[i];
        point(t, a, 0.) * vec3(scale, scale, 1.)
    });
    let mut band = |f, t, width: f32, rise: f32| {
        let half = width / span * 0.5;
        m.rings(f, 32, 6, |i, a| {
            let (u, pad) = [
                (-1., -0.22),
                (-0.91, 0.66),
                (-0.73, 1.),
                (0.73, 1.),
                (0.91, 0.66),
                (1., -0.22),
            ][i];
            point(t + u * half, a, rise * pad)
        });
    };
    let width = (span * 0.14).min(23.);
    band(BLUED, 0.49 * width / span, width, 2.7);
    band(HONEY, 0.76 * width / span, width * 0.12, 3.17);
    band(heel, 0.922, span * 0.154, 2.3);
    band(BRASS, 0.853, span * 0.016, 2.63);
    let r = (s.x * 0.19).min(6.);
    for side in [-1., 1.] {
        let n = Vec3::X * side;
        let a = if side > 0. { 0. } else { TAU * 0.5 };
        screw(
            m,
            point(0.42 * width / span, a, 2.63),
            n,
            r,
            0.62 * side,
            true,
        );
        // Inlaid lines are cut on the same section as the cheek, so they
        // follow its changing width instead of hanging beside the waist.
        for (offset, finish, radius) in
            [(0.47, BRASS, 0.78), (0.53, WOOD, 0.67), (-0.38, BLUED, 1.1)]
        {
            m.tube(finish, 5, 17, |i| {
                let t = i as f32 / 16.;
                (
                    point(
                        0.1 + t * 0.77,
                        a + side * (offset + 0.071 * (t * TAU).sin()),
                        0.18,
                    ),
                    radius,
                )
            });
        }
        for slope in [-1., 1.] {
            for i in 0..18 {
                let t = 0.345 + 0.022 * i as f32;
                m.tube(heel, 4, 7, |j| {
                    let u = j as f32 / 6. - 0.5;
                    (point(t + slope * 0.13 * u, a + u * 0.50, 0.08), 0.45)
                });
            }
        }
    }
    let crown = TAU * 0.25;
    for offset in [-0.21, 0., 0.21] {
        m.tube(if offset == 0. { BLUED } else { HONEY }, 6, 16, |i| {
            let t = i as f32 / 15.;
            (
                point(
                    0.11 + t * 0.76,
                    crown + offset * (0.4 + 0.6 * (TAU * t * 0.5).sin()),
                    0.1,
                ),
                if offset == 0. { 1.36 } else { 0.63 },
            )
        });
    }
    let p = point(0.62, crown, 0.);
    m.collar(BLUED, p, Vec3::Y, r * 1.62, 2.9);
    m.collar(HONEY, p + Vec3::Y * 1.44, Vec3::Y, r * 1.24, 0.85);
    screw(m, p + Vec3::Y * 1.78, Vec3::Y, r * 0.83, -0.62, false);
}

pub(super) fn panel(m: &mut Form, s: Vec3, bevel: f32, wood: bool, warm: bool) {
    let land = s - Vec3::splat(bevel.clamp(1., s.min_element() * 0.81));
    let r = (land.y * 0.26).clamp(1.4, 4.65);
    if land.z < 4. * r || land.y < 2.2 {
        return;
    }
    let plate = if warm { BRASS } else { BLUED };
    let edge = if warm { GOLD } else { WORN };
    let h = land.y;
    let z = land.z;
    for side in [-1., 1.] {
        let n = Vec3::X * side;
        let u = Vec3::Z * (-side);
        let p = n * s.x;
        let broad = h > 10. && z > 52.;
        if broad && !wood {
            // A continuous bevel around a dark hollow, then individually
            // shouldered louvers with gaps wide enough to read in motion.
            stamp(m, edge, p, u * z * 0.946, Vec3::Y * h * 0.87, 1.13);
            stamp(m, INK, p + n * 1.01, u * z * 0.91, Vec3::Y * h * 0.76, 1.1);
            stamp(m, plate, p + n * 2., u * z * 0.86, Vec3::Y * h * 0.66, 1.18);
            let vent = p + n * 3.1 + Vec3::Z * z * 0.1;
            stamp(m, INK, vent, u * z * 0.37, Vec3::Y * h * 0.53, 0.79);
            let angle = Quat::from_rotation_x(-0.32);
            for i in -3..=3 {
                let offset = Vec3::Z * (z * i as f32 * 0.084);
                stamp(
                    m,
                    WORN,
                    vent + n * 0.77 + offset,
                    angle * u * (z * 0.022),
                    angle * Vec3::Y * h * 0.435,
                    1.44,
                );
            }
            for direction in [-1., 1.] {
                stamp(
                    m,
                    BRASS,
                    p + n * 2.94 + Vec3::Z * z * (-0.457) + Vec3::Y * h * 0.27 * direction,
                    u * z * 0.10,
                    Vec3::Y * 0.71,
                    0.62,
                );
            }
            // The upper rail rolls onto two discrete feet at the ends.
            let rail = p + Vec3::Y * h * 0.94;
            m.fillet(plate, rail, vec3(6., 5.6, z * 1.79), 1.58, Quat::IDENTITY);
            for k in [-0.77, 0.77] {
                m.fillet(
                    edge,
                    rail + Vec3::Z * z * k,
                    vec3(8., 9., z * 0.09),
                    1.6,
                    Quat::IDENTITY,
                );
            }
        } else if broad && wood {
            for i in -4..=4 {
                let turn = Quat::from_rotation_x(0.33);
                stamp(
                    m,
                    INK,
                    p + Vec3::Z * z * i as f32 * 0.127,
                    turn * u * 1.7,
                    turn * Vec3::Y * h * 0.62,
                    0.81,
                );
            }
        } else if !wood {
            stamp(m, INK, p, u * z * 0.89, Vec3::Y * h * 0.8, 1.08);
            stamp(m, WORN, p + n, u * z * 0.63, Vec3::Y * h * 0.32, 0.84);
        }
        for (k, roll) in [(-0.73, -0.64), (0.73, 1.23)] {
            let rise = if wood {
                0.
            } else if broad {
                3.1
            } else {
                1.
            };
            screw(
                m,
                p + n * rise + Vec3::Z * z * k,
                n,
                r,
                roll,
                warm || wood || broad,
            );
        }
    }
    if land.x < 5. || z < 41. {
        return;
    }
    let top = Vec3::Y * s.y;
    if wood {
        let h = land.x.min(20.) * 0.58;
        m.fillet(
            plate,
            top - Vec3::Z * z * 0.65,
            vec3(land.x * 1.75, 1.92, h * 2.),
            0.88,
            Quat::IDENTITY,
        );
        screw(
            m,
            top + Vec3::Y - Vec3::Z * z * 0.65,
            Vec3::Y,
            h * 0.42,
            0.79,
            true,
        );
    } else {
        for side in [-1., 1.] {
            let at = top + Vec3::X * land.x * side * 0.8;
            m.fillet(plate, at, vec3(4.8, 4.16, z * 1.88), 1.1, Quat::IDENTITY);
            stamp(
                m,
                edge,
                at + Vec3::Y * 2.04,
                Vec3::Z * z * 0.89,
                Vec3::X * 0.83,
                0.48,
            );
        }
        if h < 11. {
            for i in 0..8 {
                let at = top - Vec3::Z * z * (0.12 + i as f32 * 0.108);
                stamp(
                    m,
                    BLUED,
                    at,
                    Vec3::Z * z * 0.036,
                    Vec3::X * land.x * 0.79,
                    2.15,
                );
            }
        }
        let back = Vec3::Z * s.z;
        if h > 20. && land.x > 15. {
            // Swage the last shoulder into the socket. Tight returns catch
            // light in the strip between a narrower stock and the cover.
            let seam = bevel.clamp(4., 14.);
            let profile = [
                (-1.39, -0.62),
                (-1.19, 1.6),
                (-0.67, 2.),
                (-0.35, 1.3),
                (0.03, -2.2),
                (0.17, -seam),
            ];
            m.rings(plate, 32, profile.len(), |i, a| {
                let (depth, pad) = profile[i];
                let x = a.cos().abs().powf(0.37).copysign(a.cos());
                let y = a.sin().abs().powf(0.37).copysign(a.sin());
                vec3((s.x + pad) * x, (s.y + pad) * y, s.z + depth * seam)
            });
            for side in [-1., 1.] {
                let anchor = vec3(side * (s.x + 1.54), 0., s.z - seam * 0.87);
                screw(
                    m,
                    anchor,
                    Vec3::X * side,
                    (seam * 0.37).min(4.8),
                    side * 0.58,
                    false,
                );
            }
        }
        let h = land.y.min(17.);
        let w = land.x;
        stamp(m, edge, back, Vec3::X * w * 0.95, Vec3::Y * h * 0.92, 1.55);
        stamp(
            m,
            INK,
            back + Vec3::Z * 1.51,
            Vec3::X * w * 0.86,
            Vec3::Y * h * 0.7,
            0.92,
        );
        for side in [-1., 1.] {
            screw(
                m,
                back + vec3(w * side * 0.62, 0., 2.37),
                Vec3::Z,
                (h * 0.47).min(3.3),
                side * 0.77,
                true,
            );
        }
        stamp(
            m,
            WORN,
            back + Vec3::Z * 2.4,
            Vec3::X * w * 0.31,
            Vec3::Y * h * 0.28,
            1.48,
        );
    }
}
