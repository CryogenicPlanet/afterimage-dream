//! Resolve the landing before the animation starts. The cause of a fall is
//! known once. Changing course mid-pose would slide both feet on the floor.
use crate::{
    data::{heading, xz},
    navigation::Solid,
    wardrobe::{Motion, Strike},
};
use glam::{Quat, Vec3};

// Sample along the same skeleton used to hit a falling person. Candidate
// directions are ordered by deflection, with the unaltered impulse first.
pub(super) fn constrained(
    mut m: Motion,
    start: Strike,
    direction: Vec3,
    at: Vec3,
    force: f32,
    solids: &[Solid],
) -> Strike {
    let root = xz(m.pos, m.floor);
    let near: Vec<_> = solids
        .iter()
        .filter(|s| {
            s.above_floor(m.floor)
                && (s.center - root)
                    .abs()
                    .cmple(s.size * 0.5 + Vec3::splat(2.2))
                    .all()
        })
        .collect();
    let mut best = start;
    let mut cost = f32::INFINITY;
    let dir = if direction.with_y(0.).length_squared() < 1e-5 {
        direction + xz(-heading(m.yaw), 0.) * 0.12
    } else {
        direction
    };
    for angle in [
        0_f32, 24., -24., 45., -45., 67., -67., 84., -84., 99., -99., 126., -126., 153., -153.,
        180.,
    ] {
        let mut s = start;
        s.impulse(
            &m,
            Quat::from_rotation_y(angle.to_radians()) * dir,
            at,
            force,
        );
        if near.is_empty() || !s.active() {
            return s;
        }
        m.strike = Some(s);
        let mut penalty = 0.;
        for phase in [
            0.18, 0.28, 0.34, 0.4, 0.46, 0.51, 0.55, 0.60, 0.67, 0.77, 0.91, 1.,
        ] {
            m.collapse = phase;
            let centers = m.strike_centers().expect("active strike");
            for solid in &near {
                for (center, radius) in centers.iter().zip([0.105, 0.14, 0.19, 0.18, 0.222, 0.15]) {
                    let outside = (*center - solid.center).abs() - solid.size * 0.5;
                    let overlap =
                        (radius - outside.max(Vec3::ZERO).length() - outside.max_element().min(0.))
                            .max(0.);
                    penalty += overlap * overlap;
                }
            }
            if penalty >= cost {
                break;
            }
        }
        if penalty == 0. {
            return s;
        }
        if penalty < cost {
            best = s;
            cost = penalty;
        }
    }
    best
}
