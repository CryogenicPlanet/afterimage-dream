//! One detonation, reconstructed from its layer clock for every view.
use crate::{
    geometry::{Batch, Paint, Shape, hash, transform},
    stage::Camera,
};
use glam::{Mat4, Quat, Vec3, vec3};
use std::f32::consts::TAU;

const SLICES: usize = 14;
const GAS: f32 = 185.;
const DUST: f32 = 186.;
const CHIP: f32 = 187.;
const EMBER: f32 = 188.;
const FRONT: f32 = 189.;

/// A negative heat marks the stationary, unwarped part of the fracture.
/// Its material needs the wall tint and the depth of the original facing.
pub(crate) fn masonry(paint: Paint, half: f32) -> Paint {
    // Lacquered partitions carry the marquetry width in the third slot.
    let wood = if paint.1[3] == 34. { paint.1[2] } else { 0. };
    Paint(paint.0, [half, wood, -1., CHIP])
}

fn fade(age: f32, start: f32, end: f32) -> f32 {
    let t = ((age - start) / (end - start)).clamp(0., 1.);
    1. - t * t * (3. - 2. * t)
}

// Keep the trajectory and shutter endpoints in metres. A ribbon viewed
// end-on widens to its cross section in the vertex shader.
fn streak(b: &mut Batch, from: Vec3, to: Vec3, width: f32, paint: Paint) {
    if paint.0[3] < 0.002 {
        return;
    }
    let mut m = Mat4::from_translation((from + to) * 0.5);
    m.x_axis = (to - from).extend(0.);
    m.z_axis.z = width;
    b.put(Shape::Plane, m, paint);
}

/// Gravity, one inelastic rebound and a short skid. The returned clock
/// drives spin, slowing on impact and stopping with the slide.
fn flight(origin: Vec3, v: Vec3, floor: f32, age: f32) -> (Vec3, f32, f32) {
    let speed = (v.y * v.y + 19.62 * (origin.y - floor).max(0.)).sqrt();
    let hit = (v.y + speed) / 9.81;
    if age < hit {
        return (origin + v * age - Vec3::Y * (4.905 * age * age), age, hit);
    }
    let u = age - hit;
    let bounce = speed * 0.23;
    let land = 2. * bounce / 9.81;
    let slide = (u - land).clamp(0., 0.18);
    let spin = hit + 0.43 * (u.min(land) + slide * (1. - slide / 0.36));
    let y = floor + (u * (bounce - 4.905 * u)).max(0.);
    ((origin + v * spin).with_y(y), spin, hit)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    b: &mut Batch,
    camera: Camera,
    center: Vec3,
    normal: Vec3,
    radius: f32,
    age: f32,
    fractured: bool,
    seed: u32,
) {
    if !(0.0..2.25).contains(&age) {
        return;
    }
    let r = radius.clamp(0.3, 8.);
    let n = normal.try_normalize().unwrap_or(Vec3::Y);
    let (a, z) = n.any_orthonormal_pair();
    let h = |i: u32| hash(seed.wrapping_add(i) as usize);
    let tangent = |angle: f32| a * angle.cos() + z * angle.sin();
    let forward = camera.matrix(1, 1).row(3).truncate();
    let start = b.alpha.get(&Shape::Plane).map_or(0, Vec::len);
    let blast = 1. - (-age * 17.).exp();
    let heat = fade(age, 0.032, 0.54);
    let flow = age + 1.12 * (1. - (-3.7 * age).exp());
    let scale = r.sqrt();
    // The room deck is at y=0. Above it a vertical normal also denotes air.
    let airborne = n.y > 0.96 && center.y > 0.12;
    let floor = center.y.min(0.);
    let bias = if airborne { -0.52 } else { 0. };

    // Sample one continuous field on independently depth-tested sections.
    // Reorient the sections in each reflected view, never the noise field.
    let extent = r * (0.39 + 0.89 * blast + 0.19 * age);
    let origin = center
        + n * r * (0.075 + 0.235 * blast + 0.41 * bias)
        + Vec3::Y * scale * age * (0.56 + 0.23 * age)
        + tangent(h(0) * TAU) * (0.13 * age * scale);
    let step = 2. / SLICES as f32;
    let opacity = fade(age, 0.19, 2.25) * if fractured { 0.97 } else { 0.81 };
    let fine = fade(age, 0.38, 0.83);
    for i in 0..SLICES {
        // Hand alternate sections' optical thickness to their neighbours
        // as the fine filaments cool. Keep the sample locations stable.
        let weight = if i % 2 == 0 { fine } else { 2. - fine };
        if weight == 0. {
            continue;
        }
        let layer = 1. - (i as f32 + 0.5) * step;
        b.moving(
            Shape::Plane,
            transform(
                origin + forward * (layer * extent),
                Vec3::splat(extent),
                Quat::IDENTITY,
            ),
            Paint(
                [h(1), heat, flow, opacity],
                [extent, layer, step * weight, GAS],
            ),
            origin.extend(0.).to_array(),
        );
    }

    // A wall fails across the pressure footprint before the hot gas has
    // expanded. Loft the pulverised facing in a shallow volume on both sides.
    // In free air there is no surface normal, so let the cloud expand evenly.
    if fractured && age < 0.24 {
        let aspect = if airborne { 1. } else { 0.22 + 0.18 * blast };
        let offset = 0.075 * r * blast - (r * 0.05).min(0.15);
        let at = center + n * offset + Vec3::Y * age * scale * 0.32;
        let reach = r * (1.39 + 0.20 * blast);
        let density = 0.96 * fade(age, 0.018, 0.24);
        // Match the shader's spacing along the view ray in the unit sphere.
        let ray = (at - vec3(camera.p.x, camera.eye, camera.p.y)).normalize_or(forward);
        let depth = reach / (ray + n * ((aspect.recip() - 1.) * ray.dot(n))).length();
        let layers = 6;
        let step = 2. / layers as f32;
        for i in 0..layers {
            let layer = 1. - (i as f32 + 0.5) * step;
            let mut m = Mat4::from_translation(at + ray * (layer * depth));
            m.x_axis.x = reach;
            m.y_axis = n.extend(0.);
            b.moving(
                Shape::Plane,
                m,
                Paint([h(4), heat, age, density], [reach, layer, step, GAS]),
                at.extend(aspect).to_array(),
            );
        }
    }
    // Dust kicks across the deck only where the pressure footprint meets it.
    let height = center.y - floor;
    if fractured && height < r && age < 0.72 {
        let span = (r * r - height * height).sqrt();
        for i in 0u32..18 {
            let u = |j: u32| h(310 + 7 * i + j);
            let direction = crate::geometry::radial(i as f32 * 2.4 + u(0) * 0.45);
            let root = center.with_y(floor + 0.05) + direction * (span * 0.41 * u(1));
            let travel = span * (0.42 + u(2) * 0.51 + blast * 0.43);
            let tip = root + direction * travel + Vec3::Y * (0.048 + age * u(3) * 0.47);
            let alpha = 0.80 * fade(age, 0.035, 0.35 + 0.37 * u(4));
            streak(
                b,
                root,
                tip,
                span * (0.16 + 0.31 * u(5) + age * 0.32),
                Paint([u(6), 0.31 * heat, 0.62, alpha], [age, 0., 0., DUST]),
            );
        }
    }

    // The pressure wake skims the struck surface, ahead of the gas.
    if age < 0.3 && !airborne {
        let spread = r * (0.25 + 1.89 * (1. - (-age * 11.).exp()));
        b.put(
            Shape::Plane,
            transform(
                center + n * (0.035 + r * 0.028),
                Vec3::splat(2. * spread),
                Quat::from_rotation_arc(Vec3::Y, n),
            ),
            Paint(
                [h(2), heat, 0., 0.77 * fade(age, 0.042, 0.3)],
                [age, 0., 0., FRONT],
            ),
        );
    }

    // A few fast fingers break out of the body. Their trailing dust
    // broadens as drag brings them to rest, then drifts into the updraft.
    for i in 0u32..25 {
        let u = |j: u32| h(i * 11 + 10 + j);
        let ray = tangent(i as f32 * 2.4 + h(3) * TAU + u(0) * 0.56);
        let dir = (ray + n * (u(1).powi(2) + bias) * 1.86).normalize();
        let run = r * (0.09 + (0.89 + 1.02 * u(2)) * (1. - (-age * 9.4).exp()));
        let p = center + n * (0.046 * r) + Vec3::Y * (age * scale * (0.12 + 0.59 * u(3)));
        let wide = r * (0.052 + 0.42 * u(4).powi(2) + age * 0.58);
        let alpha = fade(age, 0.081, 0.48 + 1.03 * u(6)) * if fractured { 0.73 } else { 0.48 };
        streak(
            b,
            p + dir * run * (0.07 + 0.4 * u(7)),
            p + dir * run,
            wide,
            Paint([u(5), heat, u(8), alpha], [age, 0., 0., DUST]),
        );
    }

    // Sparks outpace the rubble. Only a fractured surface sheds solid chips.
    for i in 0u32..if fractured { 190 } else { 83 } {
        let u = |j: u32| h(500 + i * 17 + j);
        let stone = i >= 110;
        let spoke = tangent(TAU * u(0));
        // The far facing sheds fragments into the space beyond the wall.
        let far = stone && n.y.abs() < 0.6 && u(15) < 0.39;
        let normal = if far { -n } else { n };
        let dir = (spoke * (0.24 + u(1)) + normal * (0.07 + 1.12 * u(2) + bias)).normalize();
        let spread = if stone { 0.84 } else { 0.41 };
        let lift = if far { 0.32 } else { 0. };
        let p = center + normal * (lift + r * 0.065) + spoke * (r * spread * u(3));
        let mass = u(4).powi(3);
        let speed = if stone {
            1.1 + 4.1 * u(5)
        } else {
            4.3 + 15. * u(5)
        };
        let v = (dir * speed + Vec3::Y * (0.3 + u(6))) * (scale.min(1.8) * (1. - 0.48 * mass));
        if stone {
            let size = (0.022 + 0.162 * mass) * scale;
            let dims = vec3(1., 0.17 + 0.53 * u(8), 0.31 + 0.66 * u(9)) * size;
            let bottom = floor + 0.5 * dims.y + 0.002;
            let launch = p.with_y(p.y.max(bottom));
            let (pos, spin, hit) = flight(launch, v, bottom, age);
            // Fines bounce up where the heavier fragments first hit the deck.
            let t = age - hit;
            if mass > 0.12 && (0.0..0.87).contains(&t) {
                let at = (launch + v * hit).with_y(floor + 0.025);
                let skid = v.with_y(0.) * (0.11 * (1. - (-5. * t).exp()));
                let lift = Vec3::Y * (0.09 + t * (0.13 + 0.38 * u(14)));
                let opacity = (1. - fade(t, 0., 0.055)) * fade(t, 0.09, 0.87);
                streak(
                    b,
                    at + skid * 0.3,
                    at + skid + lift,
                    (0.09 + t * 0.85) * scale,
                    Paint([u(15), 0., u(16), 0.58 * opacity], [t, 0., 0., DUST]),
                );
            }
            let axis = (spoke + Vec3::Y * u(10)).normalize();
            let rot = Quat::from_axis_angle(axis, u(11) * TAU + spin * (5. + u(12) * 23.))
                * Quat::from_rotation_y(u(8) * TAU);
            let rest = Quat::from_rotation_y(spin * 2. + u(8) * TAU);
            let rot = rest.slerp(rot, fade(age - spin, 0., 0.27));
            let palette = [0x49312a, 0xac8565, 0x85533c, 0xe1bea0, 0x704942, 0x30232a];
            let paint = Paint::new(palette[i as usize % palette.len()], 0.87, 0., heat, CHIP);
            let keep = fade(age, 1.48 + u(7) * 0.51, 2.25);
            let pos = pos - Vec3::Y * (0.5 * dims.y * (1. - keep));
            b.moving(
                Shape::Block,
                transform(pos, dims * keep, rot),
                paint,
                center.extend(u(13)).to_array(),
            );
        } else {
            let life = 0.18 + u(7).powi(2) * if fractured { 1.41 } else { 0.63 };
            if age >= life {
                continue;
            }
            let at = |t: f32| {
                let k = 3.7 + u(9) * 2.1;
                let drift = (1. - (-k * t).exp()) / k;
                let q = p + v * drift - Vec3::Y * (4.905 * t * t);
                q.with_y(q.y.max(floor + 0.014))
            };
            let head = at(age);
            let shutter = 0.005 + u(8) * 0.012;
            let tail = at((age - shutter).max(0.));
            let width = scale * (0.006 + 0.016 * mass);
            let alpha = (0.34 + 0.61 * u(10)) * fade(age, life * 0.31, life);
            streak(
                b,
                tail,
                head,
                width,
                Paint([u(9), heat, 0., alpha], [age, 0., 0., EMBER]),
            );
            // A dim second exposure follows the same world-space arc.
            if i % 5 == 0 && (0.036..0.43).contains(&age) {
                let past = age - 0.033;
                streak(
                    b,
                    at((past - shutter).max(0.)),
                    at(past),
                    width * 1.25,
                    Paint(
                        [u(9), heat, 1., 0.33 * alpha * fade(age, 0.18, 0.43)],
                        [age, 0., 0., EMBER],
                    ),
                );
            }
        }
    }
    // Preserve the existing foreground's order. Interleave just this event's
    // embers and dust with the absorbing gas, back to front.
    let planes = &mut b.alpha.get_mut(&Shape::Plane).unwrap()[start..];
    let depth = |m: &crate::geometry::Instance| forward.dot(m.transform.w_axis.truncate());
    planes.sort_unstable_by(|a, b| depth(b).total_cmp(&depth(a)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spall_front_covers_the_opening_on_the_impact_tick_and_clears() {
        let at = vec3(6.4, 1.2, -7.84);
        for (age, fractured, expected) in [(0., true, true), (0., false, false), (1., true, false)]
        {
            let mut batch = Batch::default();
            draw(
                &mut batch,
                Camera::default(),
                at,
                Vec3::Z,
                3.,
                age,
                fractured,
                23,
            );
            let front: Vec<_> = batch.alpha[&Shape::Plane]
                .iter()
                .filter(|i| i.params[3] == GAS && i.motion[3] > 0.)
                .collect();
            assert_eq!(!front.is_empty(), expected);
            if expected {
                let mut depth = 0.;
                for slice in front {
                    assert!(slice.params[0] > 3.5);
                    depth += slice.params[2] * slice.tint[3];
                    assert!(slice.transform.is_finite());
                }
                assert!(depth > 1.5);
            }
        }
    }
}
